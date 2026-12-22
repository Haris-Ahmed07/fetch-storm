//! Background jobs that run a download and record its progress and outcome in the store.

use std::path::Path;
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::Instant;

use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::constants::CHECKSUM_MISMATCH_TEXT;
use super::error::{io_error, EngineError};
use super::reserve::file_name_lossy;

use super::types::{DownloadPlan, Engine, Finished, ProgressEvent, RunningJob, SharedStore};
use crate::bandwidth::Throttle;
use crate::checksum::Checksum;
use crate::constants::{EVENT_QUEUE, STORE_INTERVAL};
use crate::job_report::record_active_time;
use crate::model::Status;
use crate::store::{Store, StoreError};

/// Marks the download as running, then runs it on the given runtime.
///
/// The task writes progress and the final status to the store.
/// A cancelled job saves its segments but not a status, so the caller decides the next status.
///
/// # Errors
///
/// Returns an error when the store cannot be updated.
pub async fn spawn_job(
    handle: &Handle,
    engine: &Engine,
    store: SharedStore,
    id: i64,
    plan: DownloadPlan,
    cancel: CancellationToken,
    throttle: Arc<Throttle>,
) -> Result<RunningJob, EngineError> {
    store_call(handle, &store, move |s| {
        s.update_status(id, Status::Downloading, None)
    })
    .await?;
    let (ui_events, events) = mpsc::channel(EVENT_QUEUE);
    let job = Job {
        handle: handle.clone(),
        engine: engine.clone(),
        store,
        id,
        checksum: plan.checksum.clone(),
    };
    let task = handle.spawn(job.run(plan, cancel, ui_events, throttle));
    Ok(RunningJob { events, task })
}

/// One running download and the handles it needs to report to the store.
struct Job {
    handle: Handle,
    engine: Engine,
    store: SharedStore,
    id: i64,
    /// The file must match it before the download counts as completed.
    checksum: Option<Checksum>,
}

impl Job {
    /// Drives the download, saves progress now and then and records the outcome.
    async fn run(
        self,
        plan: DownloadPlan,
        cancel: CancellationToken,
        ui_events: mpsc::Sender<ProgressEvent>,
        throttle: Arc<Throttle>,
    ) {
        let started = Instant::now();
        let planned_total = plan.total_bytes;
        let planned_name = plan.file_name();
        let (events_tx, mut events_rx) = mpsc::channel(EVENT_QUEUE);
        let download = self
            .engine
            .download_paced(plan, events_tx, cancel, throttle);
        tokio::pin!(download);

        let mut last_saved = Instant::now();
        let mut latest: Option<ProgressEvent> = None;
        let result = loop {
            tokio::select! {
                result = &mut download => break result,
                Some(event) = events_rx.recv() => {
                    if last_saved.elapsed() >= STORE_INTERVAL {
                        last_saved = Instant::now();
                        self.save_progress(&event).await;
                    }
                    // A closed or full UI queue only means nobody is watching right now.
                    let _ = ui_events.try_send(event.clone());
                    latest = Some(event);
                }
            }
        };
        // The final event can still be queued when the download future finishes.
        while let Ok(event) = events_rx.try_recv() {
            latest = Some(event);
        }
        record_active_time(&self.handle, &self.store, self.id, started).await;
        self.record_outcome(&planned_name, planned_total, latest, result)
            .await;
    }

    /// Saves progress and ignores a failure.
    async fn save_progress(&self, event: &ProgressEvent) {
        // A missed periodic save is harmless: the next one or the final write replaces it.
        drop(self.save_state(event).await);
    }

    /// Saves bytes, segments and validator together, so a resume matches the part file.
    ///
    /// # Errors
    ///
    /// Returns an error when the store call fails.
    async fn save_state(&self, event: &ProgressEvent) -> Result<(), EngineError> {
        let (id, event) = (self.id, event.clone());
        store_call(&self.handle, &self.store, move |s| {
            s.update_progress(id, event.downloaded_bytes, event.total_bytes)?;
            s.save_resume_state(id, event.validator.as_deref(), &event.segments)
        })
        .await
    }

    /// Hashes the finished file off the async threads. `None` when no checksum is set.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be read or the hashing task fails.
    async fn verify_checksum(&self, path: &Path) -> Result<Option<bool>, EngineError> {
        let Some(checksum) = self.checksum.clone() else {
            return Ok(None);
        };
        let path = path.to_path_buf();
        self.handle
            .spawn_blocking(move || checksum.matches_file(&path))
            .await?
            .map(Some)
            .map_err(io_error("read the file for the checksum"))
    }

    /// Writes the result of the download to the store: done, failed or paused.
    async fn record_outcome(
        &self,
        planned_name: &str,
        planned_total: Option<u64>,
        latest: Option<ProgressEvent>,
        result: Result<Finished, EngineError>,
    ) {
        let id = self.id;
        let outcome = match result {
            Ok(finished) => {
                let final_name =
                    file_name_lossy(&finished.final_path).filter(|name| name != planned_name);
                let total = latest.and_then(|event| event.total_bytes).or(planned_total);
                let verdict = ChecksumVerdict::of(self.verify_checksum(&finished.final_path).await);
                store_call(&self.handle, &self.store, move |s| {
                    if let Some(name) = final_name {
                        s.update_file_name(id, &name)?;
                    }
                    s.update_progress(id, finished.bytes, total.or(Some(finished.bytes)))?;
                    s.delete_segments(id)?;
                    if verdict == ChecksumVerdict::Matched {
                        s.set_checksum_verified(id)?;
                    }
                    s.update_status(id, verdict.status(), verdict.error())
                })
                .await
            }
            // Pause and delete cancel the job. The caller sets the status, but the
            // segments must be saved so a resume continues from the right offsets.
            Err(EngineError::Cancelled) => match &latest {
                Some(event) => self.save_state(event).await,
                None => Ok(()),
            },
            Err(error) => {
                let text = error.to_string();
                let saved = match &latest {
                    Some(event) => self.save_state(event).await,
                    None => Ok(()),
                };
                saved.and(
                    store_call(&self.handle, &self.store, move |s| {
                        s.update_status(id, Status::Failed, Some(&text))
                    })
                    .await,
                )
            }
        };
        // Nothing is left to report to: the row may be deleted, or the database is gone.
        // The part file stays on disk, so no data is lost either way.
        drop(outcome);
    }
}

/// The result of checking a finished file against its checksum.
#[derive(Debug, PartialEq, Eq)]
enum ChecksumVerdict {
    /// The row has no checksum.
    NotSet,
    /// The file hash equals the checksum.
    Matched,
    /// The file hash differs from the checksum.
    Mismatch,
    /// The file could not be read. The text says why.
    Unreadable(String),
}

impl ChecksumVerdict {
    /// Turns the result of the checksum check into a verdict.
    fn of(result: Result<Option<bool>, EngineError>) -> Self {
        match result {
            Ok(None) => Self::NotSet,
            Ok(Some(true)) => Self::Matched,
            Ok(Some(false)) => Self::Mismatch,
            Err(error) => Self::Unreadable(error.to_string()),
        }
    }

    /// Returns the status the row gets for this verdict.
    fn status(&self) -> Status {
        match self {
            Self::NotSet | Self::Matched => Status::Completed,
            Self::Mismatch | Self::Unreadable(_) => Status::Failed,
        }
    }

    /// Returns the error text the row gets for this verdict, if any.
    fn error(&self) -> Option<&str> {
        match self {
            Self::NotSet | Self::Matched => None,
            Self::Mismatch => Some(CHECKSUM_MISMATCH_TEXT),
            Self::Unreadable(text) => Some(text),
        }
    }
}

/// Locks the shared store.
///
/// A poisoned lock only means another thread panicked, and the database itself is
/// still valid.
pub fn lock_store(store: &SharedStore) -> MutexGuard<'_, Store> {
    store.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs a store call on a blocking thread, so `SQLite` never stalls an async task.
///
/// # Errors
///
/// Returns an error when the call fails or its thread panics.
pub(crate) async fn store_call<T: Send + 'static>(
    handle: &Handle,
    store: &SharedStore,
    action: impl FnOnce(&Store) -> Result<T, StoreError> + Send + 'static,
) -> Result<T, EngineError> {
    let store = Arc::clone(store);
    handle
        .spawn_blocking(move || action(&lock_store(&store)))
        .await?
        .map_err(EngineError::from)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Mutex;

    use super::*;
    use crate::engine::Segment;
    use crate::model::{Engine as EngineKind, NewDownload, Priority};

    fn store_with_running_row() -> (SharedStore, i64) {
        let store = Store::open_in_memory().expect("store");
        let id = store
            .insert(&NewDownload {
                url: "http://example.com/a".to_owned(),
                file_name: "a".to_owned(),
                save_dir: PathBuf::from("/tmp"),
                total_bytes: Some(10),
                priority: Priority::Normal,
                engine: EngineKind::Http,
                video: None,
                torrent: None,
                created_at: 1,
                checksum: None,
            })
            .expect("insert");
        store
            .update_status(id, Status::Downloading, None)
            .expect("update");
        (Arc::new(Mutex::new(store)), id)
    }

    fn job(store: &SharedStore, id: i64) -> Job {
        Job {
            handle: Handle::current(),
            engine: Engine::new().expect("engine"),
            store: Arc::clone(store),
            id,
            checksum: None,
        }
    }

    fn event(downloaded: u64) -> ProgressEvent {
        ProgressEvent {
            downloaded_bytes: downloaded,
            total_bytes: Some(10),
            speed_bytes_per_sec: 0,
            eta_secs: None,
            segments: vec![Segment {
                start: 0,
                end: Some(9),
                downloaded,
            }],
            validator: Some("tag".to_owned()),
            notice: None,
            peers: None,
        }
    }

    #[tokio::test]
    async fn cancelled_job_saves_segments_but_keeps_the_status() {
        let (store, id) = store_with_running_row();

        job(&store, id)
            .record_outcome("a", Some(10), Some(event(5)), Err(EngineError::Cancelled))
            .await;

        let guard = lock_store(&store);
        let row = &guard.list().expect("list")[0];
        assert_eq!(row.status, Status::Downloading);
        assert_eq!(row.downloaded_bytes, 5);
        let state = guard.resume_state(id).expect("state");
        assert_eq!(state.segments[0].downloaded, 5);
        assert_eq!(state.validator.as_deref(), Some("tag"));
    }

    #[tokio::test]
    async fn failed_job_stores_progress_segments_and_error() {
        let (store, id) = store_with_running_row();

        job(&store, id)
            .record_outcome("a", Some(10), Some(event(5)), Err(EngineError::ShortBody))
            .await;

        let guard = lock_store(&store);
        let row = &guard.list().expect("list")[0];
        assert_eq!(row.status, Status::Failed);
        assert_eq!(row.downloaded_bytes, 5);
        assert!(row.error.is_some());
        assert_eq!(guard.resume_state(id).expect("state").segments.len(), 1);
    }

    #[tokio::test]
    async fn completed_job_removes_segments_and_updates_a_taken_name() {
        let (store, id) = store_with_running_row();
        lock_store(&store)
            .save_resume_state(id, None, &event(5).segments)
            .expect("save");
        let finished = Finished {
            bytes: 10,
            final_path: PathBuf::from("/tmp/a (1)"),
        };

        job(&store, id)
            .record_outcome("a", Some(10), Some(event(10)), Ok(finished))
            .await;

        let guard = lock_store(&store);
        let row = &guard.list().expect("list")[0];
        assert_eq!(row.status, Status::Completed);
        assert_eq!(row.file_name, "a (1)");
        assert!(guard.resume_state(id).expect("state").segments.is_empty());
    }
}
