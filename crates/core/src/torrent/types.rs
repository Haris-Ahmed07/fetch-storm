//! Data types of the torrent engine: the session owner, torrent info and job input.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::AtomicU32;
use std::sync::Arc;

use librqbit::{Session, SessionOptions};
use tokio::runtime::Handle;
use tokio::sync::OnceCell;

use crate::engine::SharedStore;

/// What one torrent job needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentJobSpec {
    /// The whole `.torrent` file, as saved in the store.
    pub torrent_bytes: Vec<u8>,
    /// Folder the files are saved in.
    pub save_dir: PathBuf,
    /// Indexes of the files to download.
    pub files: Vec<usize>,
    /// Pause the torrent when it completes, so it stops seeding.
    pub stop_sharing_when_done: bool,
    /// Peers to try before the ones the trackers and the DHT find. Empty in the
    /// app. Tests use it to reach a seeder on localhost.
    pub initial_peers: Vec<SocketAddr>,
}

/// The store handle and totals of one running torrent job.
pub(super) struct TorrentJob {
    pub(super) handle: Handle,
    pub(super) store: SharedStore,
    pub(super) id: i64,
    /// The bytes of the chosen files.
    pub(super) total: u64,
}

/// One file inside a torrent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentFile {
    /// Position in the torrent. The session selects files by this number.
    pub index: usize,
    /// Path inside the torrent, as the torrent writes it.
    pub path: String,
    /// Size in bytes.
    pub size: u64,
}

/// A torrent with its info loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentMeta {
    /// Lower case hex.
    pub info_hash: String,
    pub name: String,
    /// Size of all files in bytes.
    pub total_bytes: u64,
    pub files: Vec<TorrentFile>,
    /// The whole `.torrent` file, saved so the download needs no network to restart.
    pub bytes: Vec<u8>,
}

/// The two things a magnet link tells before any peer answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagnetInfo {
    /// Lower case hex.
    pub info_hash: String,
    /// The `dn` parameter, when the link has one.
    pub display_name: Option<String>,
}

/// The state behind a `TorrentEngine`.
pub(super) struct Inner {
    /// The session keeps its resume data here, so torrents continue after a restart.
    pub(super) state_dir: PathBuf,
    /// Lets tests turn off the DHT and the public port, so they need no internet.
    pub(super) tune: Option<fn(&mut SessionOptions)>,
    pub(super) session: OnceCell<Arc<Session>>,
    /// Download limit of the whole session in bytes per second. 0 means no limit.
    pub(super) download_limit: AtomicU32,
}

/// The one librqbit session of the app. Cheap to clone. The session starts on
/// first use, so an app that never sees a torrent opens no port.
#[derive(Clone)]
pub struct TorrentEngine {
    pub(super) inner: Arc<Inner>,
}
