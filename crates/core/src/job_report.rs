//! Store writes that the video and torrent jobs share when they report progress
//! and the end of a download.

use std::time::{Duration, Instant};

use tokio::runtime::Handle;

use crate::engine::{store_call, EngineError, ProgressEvent, SharedStore};
use crate::model::Status;

/// What a finished download writes to its row before it is marked completed.
#[derive(Debug, Default)]
pub(crate) struct Completion {
    /// The final file name, when it differs from the planned one.
    pub(crate) name: Option<String>,
    /// The final size in bytes, when it is known.
    pub(crate) size: Option<u64>,
    /// A short note kept on the completed row, for example a track that was not found.
    pub(crate) notice: Option<String>,
}

/// Returns the whole seconds of a run. It rounds, and a run that did start counts at least one
/// second, so a quick download still shows a time and a zero means the time is unknown.
pub(crate) fn whole_secs(run: Duration) -> u64 {
    (run.as_secs() + u64::from(run.subsec_millis() >= 500)).max(1)
}

/// Adds the time since `started` to the running time kept on the row. Every job type calls it
/// when its run ends for any reason, so a pause and a later resume add up and the time
/// waiting in the queue never counts.
pub(crate) async fn record_active_time(
    handle: &Handle,
    store: &SharedStore,
    id: i64,
    started: Instant,
) {
    let secs = whole_secs(started.elapsed());
    // A missed time only means the row shows a shorter duration.
    drop(store_call(handle, store, move |s| s.add_active_secs(id, secs)).await);
}

/// Writes the downloaded and total bytes of an event to the row.
pub(crate) async fn save_progress(
    handle: &Handle,
    store: &SharedStore,
    id: i64,
    event: &ProgressEvent,
) {
    let event = event.clone();
    // A missed periodic save is harmless: the next one or the final write replaces it.
    drop(
        store_call(handle, store, move |s| {
            s.update_progress(id, event.downloaded_bytes, event.total_bytes)
        })
        .await,
    );
}

/// Writes the end state of a job to the row: completed, failed, or nothing when cancelled.
pub(crate) async fn record_outcome(
    handle: &Handle,
    store: &SharedStore,
    id: i64,
    result: Result<Completion, EngineError>,
) {
    let outcome = match result {
        Ok(done) => {
            store_call(handle, store, move |s| {
                if let Some(name) = done.name {
                    s.update_file_name(id, &name)?;
                }
                if let Some(size) = done.size {
                    s.update_progress(id, size, Some(size))?;
                }
                s.update_status(id, Status::Completed, done.notice.as_deref())
            })
            .await
        }
        // Pause and delete cancel the job, and the caller sets the status.
        Err(EngineError::Cancelled) => Ok(()),
        Err(error) => {
            let text = error.to_string();
            store_call(handle, store, move |s| {
                s.update_status(id, Status::Failed, Some(&text))
            })
            .await
        }
    };
    // Nothing is left to report to: the row may be deleted, or the database is gone.
    drop(outcome);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Engine, NewDownload, Priority};
    use crate::store::Store;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    #[test]
    fn a_run_rounds_to_the_nearest_second() {
        assert_eq!(whole_secs(Duration::from_millis(400)), 1);
        assert_eq!(whole_secs(Duration::from_millis(500)), 1);
        assert_eq!(whole_secs(Duration::from_millis(61_400)), 61);
    }

    #[tokio::test]
    async fn running_time_adds_up_across_a_pause_and_a_resume() {
        let store = Store::open_in_memory().expect("open");
        let id = store
            .insert(&NewDownload {
                url: "https://example.com/a".to_owned(),
                file_name: "a".to_owned(),
                save_dir: PathBuf::from("/tmp"),
                total_bytes: None,
                priority: Priority::Normal,
                engine: Engine::Http,
                video: None,
                torrent: None,
                created_at: 1,
                checksum: None,
            })
            .expect("insert");
        let store: SharedStore = Arc::new(Mutex::new(store));
        let handle = Handle::current();

        // Two runs, with a pause between them that adds nothing.
        let first = Instant::now() - Duration::from_secs(5);
        record_active_time(&handle, &store, id, first).await;
        let second = Instant::now() - Duration::from_secs(7);
        record_active_time(&handle, &store, id, second).await;

        let rows = store.lock().expect("lock").list().expect("list");
        assert_eq!(rows[0].active_secs, 12);
    }
}
