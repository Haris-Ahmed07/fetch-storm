//! The torrent session: start on first use, read torrent info, remove, limit and stop.

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use librqbit::dht::Id20;
use librqbit::limits::LimitsConfig;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, Session, SessionOptions,
    SessionPersistenceConfig,
};
use tokio::sync::OnceCell;

use super::constants::METADATA_TIMEOUT;
use super::meta::parse_torrent_bytes;
use super::types::{Inner, TorrentEngine, TorrentMeta};
use crate::engine::EngineError;

/// Wraps any librqbit error as an `EngineError::Torrent`.
pub(super) fn torrent_error(error: impl std::fmt::Display) -> EngineError {
    EngineError::Torrent(error.to_string())
}

impl TorrentEngine {
    /// Creates an engine that keeps its resume data in `state_dir`. No session starts yet.
    #[must_use]
    pub fn new(state_dir: PathBuf) -> Self {
        Self {
            inner: Arc::new(Inner {
                state_dir,
                tune: None,
                session: OnceCell::new(),
                download_limit: AtomicU32::new(0),
            }),
        }
    }

    /// Creates an engine for tests that needs no internet.
    #[cfg(test)]
    pub(crate) fn local_only(state_dir: PathBuf) -> Self {
        Self {
            inner: Arc::new(Inner {
                state_dir,
                tune: Some(make_local_only),
                session: OnceCell::new(),
                download_limit: AtomicU32::new(0),
            }),
        }
    }

    /// Returns the session, starting it on first use. Must run on a multi-thread
    /// tokio runtime, because librqbit moves its blocking disk work with `block_in_place`.
    ///
    /// # Errors
    ///
    /// Returns `EngineError` when the session folder or the session itself cannot be created.
    pub(super) async fn session(&self) -> Result<Arc<Session>, EngineError> {
        let session = self
            .inner
            .session
            .get_or_try_init(|| {
                create_session(
                    &self.inner.state_dir,
                    self.inner.tune,
                    self.inner.download_limit.load(Ordering::Relaxed),
                )
            })
            .await?;
        Ok(Arc::clone(session))
    }

    /// Reads the info of a magnet link or of a `.torrent` URL. The peers or the
    /// server must answer within `METADATA_TIMEOUT`.
    ///
    /// # Errors
    ///
    /// Returns `EngineError::TorrentTimeout` when nothing answers in time, and
    /// `EngineError::Torrent` when the session fails or the info is invalid.
    pub async fn fetch_meta(&self, link: &str) -> Result<TorrentMeta, EngineError> {
        let session = self.session().await?;
        let options = AddTorrentOptions {
            list_only: true,
            ..AddTorrentOptions::default()
        };
        let add = session.add_torrent(AddTorrent::from_url(link.trim()), Some(options));
        let response = tokio::time::timeout(METADATA_TIMEOUT, add)
            .await
            .map_err(|_| EngineError::TorrentTimeout {
                seconds: METADATA_TIMEOUT.as_secs(),
            })?
            .map_err(torrent_error)?;
        match response {
            AddTorrentResponse::ListOnly(listed) => parse_torrent_bytes(&listed.torrent_bytes),
            _ => Err(EngineError::Torrent(
                "the session did not return the torrent info".to_owned(),
            )),
        }
    }

    /// Takes the torrent out of the session. Files on disk stay.
    ///
    /// # Errors
    ///
    /// Returns `EngineError::Torrent` when the hash is invalid or the session fails.
    pub async fn remove(&self, info_hash: &str) -> Result<(), EngineError> {
        let hash = Id20::from_str(info_hash).map_err(torrent_error)?;
        let session = self.session().await?;
        // A torrent that is not in the session has nothing left to remove.
        if session.get(hash.into()).is_none() {
            return Ok(());
        }
        session
            .delete(hash.into(), false)
            .await
            .map_err(torrent_error)
    }

    /// Limits the download speed of all torrents together, in bytes per second.
    /// `None` removes the limit. It changes a running session at once.
    pub fn set_download_limit(&self, bytes_per_sec: Option<u64>) {
        let limit = bytes_per_sec.map_or(0, |bytes| u32::try_from(bytes).unwrap_or(u32::MAX));
        self.inner.download_limit.store(limit, Ordering::Relaxed);
        if let Some(session) = self.inner.session.get() {
            session.ratelimits.set_download_bps(NonZeroU32::new(limit));
        }
    }

    /// Stops the session and saves its resume data. Call it when the app closes.
    pub async fn stop(&self) {
        if let Some(session) = self.inner.session.get() {
            session.stop().await;
        }
    }
}

/// Opens the librqbit session with resume data in `state_dir` and a download limit.
///
/// # Errors
///
/// Returns `EngineError::Io` when the folder cannot be created, and `EngineError::Torrent` when librqbit fails.
async fn create_session(
    state_dir: &Path,
    tune: Option<fn(&mut SessionOptions)>,
    download_limit: u32,
) -> Result<Arc<Session>, EngineError> {
    tokio::fs::create_dir_all(state_dir)
        .await
        .map_err(|source| EngineError::Io {
            context: "create the torrent session folder",
            source,
        })?;
    // Keep resume data on disk, so torrents continue after a restart.
    let mut options = SessionOptions {
        persistence: Some(SessionPersistenceConfig::Json {
            folder: Some(state_dir.to_path_buf()),
        }),
        fastresume: true,
        ratelimits: LimitsConfig {
            upload_bps: None,
            download_bps: NonZeroU32::new(download_limit),
        },
        ..SessionOptions::default()
    };
    if let Some(tune) = tune {
        tune(&mut options);
    }
    // Every torrent sets its own output folder, so this default is never used.
    let session = Session::new_with_opts(state_dir.to_path_buf(), options)
        .await
        .map_err(torrent_error)?;
    pause_restored(&session).await;
    Ok(session)
}

/// Pauses torrents the session restored, since they would otherwise start on
/// their own and bypass the queue.
async fn pause_restored(session: &Arc<Session>) {
    let restored: Vec<_> =
        session.with_torrents(|torrents| torrents.map(|(_, handle)| handle.clone()).collect());
    for handle in restored {
        // A torrent that cannot pause stays in the session, and the queue shows its state.
        drop(session.pause(&handle).await);
    }
}

/// Test tuning that closes the DHT and public ports, so tests need no internet.
#[cfg(test)]
pub(crate) fn make_local_only(options: &mut SessionOptions) {
    use std::net::{Ipv4Addr, SocketAddr};

    use librqbit::{ListenerMode, ListenerOptions};

    options.dht = None;
    options.disable_local_service_discovery = true;
    options.ipv4_only = true;
    options.listen = Some(ListenerOptions {
        mode: ListenerMode::TcpOnly,
        listen_addr: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        enable_upnp_port_forwarding: false,
        utp_opts: None,
        announce_port: None,
        ipv4_only: true,
        max_pending_incoming_handshake_checks: 16,
    });
}
