//! Data types shared by the `services` submodules.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use fetchstorm_core::bandwidth::Allocator;
use fetchstorm_core::bridge::{IncomingLinks, PairRequest};
use fetchstorm_core::engine::{Engine, ProgressEvent, SharedStore};
use fetchstorm_core::model::VideoOptions;
use fetchstorm_core::remote::{RemoteRequest, RemoteServer};
use fetchstorm_core::torrent::{TorrentEngine, TorrentMeta};
use tokio::runtime::{Handle, Runtime};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// Store, engine and running jobs. Cheap to clone, for use in UI handlers.
#[derive(Clone)]
pub struct Services {
    pub(super) engine: Engine,
    pub(super) store: SharedStore,
    /// Every network and file task runs on this runtime, never on the UI thread.
    pub(super) handle: Handle,
    /// Keeps the app's own runtime alive when the UI did not provide one.
    pub(super) _runtime: Option<Arc<Runtime>>,
    pub(super) jobs: Rc<RefCell<HashMap<i64, ActiveJob>>>,
    /// Ids whose job is being started. They count against the limit before they run.
    pub(super) starting: Rc<RefCell<HashSet<i64>>>,
    /// Extra folders to search for yt-dlp and ffmpeg.
    pub(super) tool_dirs: Vec<PathBuf>,
    /// The one torrent session of the app. It starts on first use.
    pub(super) torrents: TorrentEngine,
    /// Cancelled when the app closes, which stops the browser bridge.
    pub(super) bridge_cancel: CancellationToken,
    /// Rows the scheduler paused. A manual pause is never in here, so it stays paused.
    pub(super) scheduler_paused: Rc<RefCell<HashSet<i64>>>,
    /// Set when the scheduler starts the queue. The finish action only applies after that.
    pub(super) finish_armed: Rc<Cell<bool>>,
    /// Rows the queue paused for a higher priority one. They go back in the queue when
    /// a slot frees. A manual pause takes the row out of this set, so it stays paused.
    pub(super) queue_paused: Rc<RefCell<HashSet<i64>>>,
    /// Shares the bandwidth between the running jobs by priority.
    pub(super) bandwidth: Allocator,
    /// The phone remote. `None` while it is off, and then nothing listens.
    pub(super) remote: Rc<RefCell<Option<RemoteServer>>>,
    pub(super) remote_sender: mpsc::Sender<RemoteRequest>,
    /// Taken once by the window, which answers the phone's requests.
    pub(super) remote_requests: Rc<RefCell<Option<mpsc::Receiver<RemoteRequest>>>>,
}

/// Two handles are equal when they share one store. The UI uses this to skip
/// redraws of components that get the same services again.
impl PartialEq for Services {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.store, &other.store)
    }
}

/// What the settings dialog shows about a running phone remote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteInfo {
    /// `None` when this computer has no local network address.
    pub url: Option<String>,
    pub port: u16,
    pub pin: String,
}

/// One video, or one playlist entry, to download.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoRequest {
    pub url: String,
    pub title: String,
    /// An estimate, shown until the job knows the real size.
    pub size: Option<u64>,
    pub options: VideoOptions,
}

/// One torrent to download, with the files the user checked.
#[derive(Debug, Clone, PartialEq)]
pub struct TorrentRequest {
    /// The magnet link, the .torrent URL or the path of the .torrent file.
    pub source: String,
    pub meta: TorrentMeta,
    /// Indexes of the checked files.
    pub files: Vec<usize>,
}

/// Something the browser bridge tells the window.
#[derive(Debug, Clone, PartialEq)]
pub enum BridgeEvent {
    Links(IncomingLinks),
    /// A browser asks to pair. The window asks the user and answers the request.
    Pair(PairRequest),
    /// The bridge cannot run. The text says why.
    Unavailable(String),
}

pub(super) struct ActiveJob {
    pub(super) cancel: CancellationToken,
    pub(super) task: JoinHandle<()>,
}

/// A download that just started. Events end when the job ends.
pub struct StartedJob {
    pub id: i64,
    pub events: mpsc::Receiver<ProgressEvent>,
}
