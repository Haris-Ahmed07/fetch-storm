//! One torrent download as a background task that reports to the store.

use std::sync::Arc;
use std::time::Instant;

use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::constants::POLL_INTERVAL;
use super::engine::torrent_error;
use super::meta::parse_torrent_bytes;
use super::progress::{failure, progress_event};
use super::start::start_torrent;
use super::types::{TorrentEngine, TorrentJob, TorrentJobSpec, TorrentMeta};
use crate::bandwidth::{Throttle, TotalCounter};
use crate::constants::{EVENT_QUEUE, STORE_INTERVAL};
use crate::engine::{store_call, EngineError, ProgressEvent, RunningJob, SharedStore};
use crate::job_report::{record_active_time, record_outcome, save_progress, Completion};
use crate::model::Status;

/// Marks the download as running, then drives the torrent on the given runtime.
///
/// Like `spawn_job`, the task writes progress and the final status to the store.
/// A cancelled job pauses the torrent and writes no status, so the caller decides it.
/// The session keeps the files, so the next start continues from them.
///
/// librqbit reads a per-torrent speed limit only when it adds the torrent, so the
/// cap of the throttle applies at the start of a job and a later change does not.
/// The limit for all jobs is set on the whole session and does change at once.
///
/// # Errors
///
/// Returns an error when the torrent bytes are invalid or the store cannot mark
/// the row as running. Failures while downloading go to the store, not here.
pub async fn spawn_torrent_job(
    handle: &Handle,
    engine: TorrentEngine,
    store: SharedStore,
    id: i64,
    spec: TorrentJobSpec,
    cancel: CancellationToken,
    throttle: Arc<Throttle>,
) -> Result<RunningJob, EngineError> {
    // Read the file list first, so a broken row fails before it is marked as running.
    let meta = parse_torrent_bytes(&spec.torrent_bytes)?;
    let total = meta.size_of(&spec.files);
    store_call(handle, &store, move |s| {
        s.update_status(id, Status::Downloading, None)
    })
    .await?;
    let (ui_events, events) = mpsc::channel(EVENT_QUEUE);
    let job = TorrentJob {
        handle: handle.clone(),
        store,
        id,
        total,
    };
    let task = handle.spawn(job.run(engine, spec, meta, cancel, ui_events, throttle));
    Ok(RunningJob { events, task })
}

impl TorrentJob {
    /// Drives the torrent, then writes the outcome to the store.
    async fn run(
        self,
        engine: TorrentEngine,
        spec: TorrentJobSpec,
        meta: TorrentMeta,
        cancel: CancellationToken,
        ui_events: mpsc::Sender<ProgressEvent>,
        throttle: Arc<Throttle>,
    ) {
        let started = Instant::now();
        let result = self
            .drive(&engine, &spec, &meta, &cancel, &ui_events, &throttle)
            .await;
        record_active_time(&self.handle, &self.store, self.id, started).await;
        self.record_outcome(result).await;
    }

    /// Adds the torrent to the session and follows it until it ends or is cancelled.
    ///
    /// # Errors
    ///
    /// Returns `EngineError::Cancelled` on cancel, and an `EngineError` when the torrent fails.
    async fn drive(
        &self,
        engine: &TorrentEngine,
        spec: &TorrentJobSpec,
        meta: &TorrentMeta,
        cancel: &CancellationToken,
        ui_events: &mpsc::Sender<ProgressEvent>,
        throttle: &Throttle,
    ) -> Result<(), EngineError> {
        let session = engine.session().await?;
        let torrent = start_torrent(&session, spec, meta, throttle.effective_cap()).await?;
        let mut counter = TotalCounter::default();
        let mut ticker = tokio::time::interval(POLL_INTERVAL);
        let mut last_saved = Instant::now();
        loop {
            tokio::select! {
                () = cancel.cancelled() => {
                    // The torrent may already be gone, and then there is nothing to pause.
                    drop(session.pause(&torrent).await);
                    self.save_progress(&progress_event(&torrent.stats(), self.total)).await;
                    return Err(EngineError::Cancelled);
                }
                _ = ticker.tick() => {}
            }
            let stats = torrent.stats();
            if let Some(message) = failure(&stats) {
                return Err(EngineError::Torrent(message));
            }
            let event = progress_event(&stats, self.total);
            counter.feed(throttle, event.downloaded_bytes);
            if last_saved.elapsed() >= STORE_INTERVAL {
                last_saved = Instant::now();
                self.save_progress(&event).await;
            }
            // A closed or full UI queue only means nobody is watching right now.
            let _ = ui_events.try_send(event);
            if stats.finished {
                if spec.stop_sharing_when_done {
                    session.pause(&torrent).await.map_err(torrent_error)?;
                }
                return Ok(());
            }
        }
    }

    /// Writes the byte counts of an event to the row.
    async fn save_progress(&self, event: &ProgressEvent) {
        save_progress(&self.handle, &self.store, self.id, event).await;
    }

    /// Writes the final state of the row: completed, failed, or nothing when cancelled.
    async fn record_outcome(&self, result: Result<(), EngineError>) {
        let result = result.map(|()| Completion {
            name: None,
            size: Some(self.total),
            notice: None,
        });
        record_outcome(&self.handle, &self.store, self.id, result).await;
    }
}
