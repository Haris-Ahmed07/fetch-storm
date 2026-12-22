//! Application services: the single entry point the UI uses for the store, the
//! download engines, the queue and the background servers.
//!
//! `Services` is split by concern. Each submodule adds one `impl Services` block.

mod bridge;
mod constants;
mod downloads;
mod folders;
mod locations;
mod queue;
mod remote;
mod scheduler;
mod settings;
mod torrent;
mod types;
mod updates;
mod video;

#[cfg(test)]
mod test_support;

use std::cell::RefCell;
use std::future::Future;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use fetchstorm_core::bandwidth::Allocator;
use fetchstorm_core::engine::{lock_store, Engine, EngineError};
use fetchstorm_core::paths;
use fetchstorm_core::store::Store;
use fetchstorm_core::torrent::TorrentEngine;
use tokio::runtime::{Builder, Handle, Runtime};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub use locations::{dev_tool_dirs, extension_dir, extension_xpi_path};
pub use types::{BridgeEvent, RemoteInfo, Services, StartedJob, TorrentRequest, VideoRequest};

use constants::{DATABASE_FILE, REMOTE_CHANNEL_CAPACITY, SHUTDOWN_TIMEOUT};
use types::ActiveJob;

impl Services {
    pub fn start() -> Result<Self, String> {
        let dir = paths::app_data_dir().ok_or("Cannot find the app data folder.")?;
        let store = Store::open(&dir.join(DATABASE_FILE)).map_err(|e| e.to_string())?;
        let session_dir = paths::torrent_session_dir().ok_or("Cannot find the app data folder.")?;
        Self::from_store(store, session_dir)
    }

    pub fn from_store(store: Store, torrent_session_dir: PathBuf) -> Result<Self, String> {
        // No job survives a restart, so a row still marked Downloading was interrupted.
        store.reset_interrupted().map_err(|e| e.to_string())?;
        let engine = Engine::new().map_err(|e| e.to_string())?;
        let (handle, runtime) = runtime_handle()?;
        let bandwidth = Allocator::new();
        let speed_limit = store.speed_limit().ok().flatten();
        bandwidth.set_global_limit(speed_limit);
        // The task ends by itself when the last clone of the allocator is gone.
        drop(bandwidth.spawn(&handle));
        let torrents = TorrentEngine::new(torrent_session_dir);
        torrents.set_download_limit(speed_limit);
        let (remote_sender, remote_requests) = mpsc::channel(REMOTE_CHANNEL_CAPACITY);
        Ok(Self {
            engine,
            store: Arc::new(Mutex::new(store)),
            handle,
            _runtime: runtime,
            jobs: Rc::default(),
            starting: Rc::default(),
            tool_dirs: dev_tool_dirs(),
            torrents,
            bridge_cancel: CancellationToken::new(),
            scheduler_paused: Rc::default(),
            finish_armed: Rc::default(),
            queue_paused: Rc::default(),
            bandwidth,
            remote: Rc::default(),
            remote_sender,
            remote_requests: Rc::new(RefCell::new(Some(remote_requests))),
        })
    }

    /// Stops every job and waits until its child process is gone. Call it when the
    /// app closes, because the process may exit without dropping the runtime.
    pub fn shutdown(&self) {
        self.bridge_cancel.cancel();
        // Dropping the server closes the port.
        drop(self.remote.borrow_mut().take());
        let jobs: Vec<ActiveJob> = self.jobs.borrow_mut().drain().map(|(_, job)| job).collect();
        for job in &jobs {
            job.cancel.cancel();
        }
        let handle = self.handle.clone();
        let torrents = self.torrents.clone();
        // A plain thread may block on the runtime, while the UI thread may be inside it.
        let waiter = std::thread::spawn(move || {
            handle.block_on(async {
                for job in jobs {
                    drop(tokio::time::timeout(SHUTDOWN_TIMEOUT, job.task).await);
                }
                // The torrent jobs have paused their torrents, so the session can save its state.
                drop(tokio::time::timeout(SHUTDOWN_TIMEOUT, torrents.stop()).await);
            });
        });
        // A panic in the waiter only means a job did not stop cleanly. The app is closing.
        drop(waiter.join());
        // The stopped jobs saved their segments. Mark their rows paused, so the list
        // is right at once and the next start resumes them.
        if let Err(error) = lock_store(&self.store).reset_interrupted() {
            eprintln!("fetchstorm: cannot mark the stopped downloads as paused: {error}");
        }
    }

    /// How many downloads run or start right now.
    pub fn running_downloads(&self) -> usize {
        self.jobs.borrow().len() + self.starting.borrow().len()
    }

    pub(super) async fn run<T: Send + 'static>(
        &self,
        task: impl Future<Output = Result<T, EngineError>> + Send + 'static,
    ) -> Result<T, String> {
        let joined = self.handle.spawn(task).await;
        joined
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }

    pub(super) async fn run_blocking<T: Send + 'static, E: ToString + Send + 'static>(
        &self,
        work: impl FnOnce() -> Result<T, E> + Send + 'static,
    ) -> Result<T, String> {
        let joined = self.handle.spawn_blocking(work).await;
        joined
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }
}

/// Uses the runtime the app already runs inside. If there is none, starts its own, so no task is
/// ever spawned without a known runtime.
fn runtime_handle() -> Result<(Handle, Option<Arc<Runtime>>), String> {
    if let Ok(handle) = Handle::try_current() {
        return Ok((handle, None));
    }
    let runtime = Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("Cannot start the download runtime: {e}"))?;
    Ok((runtime.handle().clone(), Some(Arc::new(runtime))))
}

fn unix_now() -> i64 {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    i64::try_from(seconds).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use fetchstorm_core::model::Status;

    use super::test_support::{insert_row, services_with};
    use super::*;

    #[tokio::test]
    async fn startup_marks_interrupted_downloads_as_paused() {
        let store = Store::open_in_memory().expect("store");
        let download = insert_row(&store, Path::new("/tmp"), "a.zip");
        store
            .update_status(download.id, Status::Downloading, None)
            .expect("update");

        let services = services_with(store);

        assert_eq!(services.list().expect("list")[0].status, Status::Paused);
    }

    #[test]
    fn a_runtime_is_created_when_none_is_running() {
        let (_handle, runtime) = runtime_handle().expect("runtime");
        assert!(runtime.is_some());
    }
}
