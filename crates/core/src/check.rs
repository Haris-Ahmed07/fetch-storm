//! The "Check links" step of the add dialog: what each link is and what it needs.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use tokio::runtime::Handle;
use tokio::sync::{mpsc, Semaphore};
use tokio::task::JoinSet;

use crate::engine::{Engine, EngineError, SpeedTest};
use crate::model::{CookieBrowser, Engine as EngineKind};
use crate::torrent::{TorrentEngine, TorrentMeta};
use crate::video::{default_height, detect_engine, fetch_info, locate_yt_dlp, MediaInfo};

/// Number of links probed at the same time.
pub const MAX_PARALLEL_CHECKS: usize = 4;
/// The most links one "Add links" step takes, after batch patterns are expanded.
pub const MAX_LINKS: usize = 1000;

/// What a check found out about one link. A link with an `error` cannot be added.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkCheck {
    /// The checked link.
    pub url: String,
    /// Which engine downloads the link.
    pub engine: EngineKind,
    /// The file name, or the video title.
    pub title: Option<String>,
    /// For a video, the estimate at the default quality.
    pub size: Option<u64>,
    /// Whether the server accepts range requests. Not known for videos.
    pub resumable: Option<bool>,
    /// Only measured for HTTP links.
    pub speed: Option<SpeedTest>,
    /// Only set for video links.
    pub media: Option<MediaInfo>,
    /// Only set for torrents, once their info is loaded.
    pub torrent: Option<TorrentMeta>,
    /// Why the check failed. The message is shown to the user.
    pub error: Option<String>,
}

impl LinkCheck {
    /// Creates an empty result for `url`.
    fn new(url: &str, engine: EngineKind) -> Self {
        Self {
            url: url.to_owned(),
            engine,
            title: None,
            size: None,
            resumable: None,
            speed: None,
            media: None,
            torrent: None,
            error: None,
        }
    }

    /// Creates the result for a torrent whose info is known, for example from a local `.torrent` file.
    #[must_use]
    pub fn for_torrent(url: &str, meta: TorrentMeta) -> Self {
        Self {
            title: Some(meta.name.clone()),
            size: Some(meta.total_bytes),
            torrent: Some(meta),
            ..Self::new(url, EngineKind::Torrent)
        }
    }

    /// Creates a failed result carrying the message of `error`.
    fn failed(url: &str, engine: EngineKind, error: &impl ToString) -> Self {
        Self {
            error: Some(error.to_string()),
            ..Self::new(url, engine)
        }
    }
}

/// Splits `text` into links, one per line.
///
/// Lines are trimmed, empty lines are skipped, and a repeated link is kept only
/// once, at its first place.
#[must_use]
pub fn parse_links(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(|line| seen.insert(*line))
        .map(str::to_owned)
        .collect()
}

/// Probes one link. A magnet link has to find peers first, so it can take a while.
pub async fn check_link(
    engine: &Engine,
    torrents: &TorrentEngine,
    tool_dirs: &[PathBuf],
    browser: Option<CookieBrowser>,
    url: &str,
) -> LinkCheck {
    match detect_engine(url) {
        EngineKind::Torrent => check_torrent(torrents, url).await,
        EngineKind::Video => check_video(tool_dirs, browser, url).await,
        EngineKind::Http => check_http(engine, url).await,
    }
}

/// Probes an HTTP link and measures its speed.
async fn check_http(engine: &Engine, url: &str) -> LinkCheck {
    let probe = match engine.probe(url).await {
        Ok(probe) => probe,
        Err(error) => return LinkCheck::failed(url, EngineKind::Http, &error),
    };
    // A failed speed test does not fail the link, because the probe worked and the
    // download retries on its own.
    let speed = engine.measure_speed(probe.final_url.as_str()).await.ok();
    LinkCheck {
        title: Some(probe.file_name),
        size: probe.total_bytes,
        resumable: Some(probe.accepts_ranges),
        speed,
        ..LinkCheck::new(url, EngineKind::Http)
    }
}

/// Loads the info of a torrent link.
async fn check_torrent(torrents: &TorrentEngine, url: &str) -> LinkCheck {
    match torrents.fetch_meta(url).await {
        Ok(meta) => LinkCheck::for_torrent(url, meta),
        Err(error) => LinkCheck::failed(url, EngineKind::Torrent, &error),
    }
}

/// Reads the video details of a link with `yt-dlp`.
async fn check_video(
    tool_dirs: &[PathBuf],
    browser: Option<CookieBrowser>,
    url: &str,
) -> LinkCheck {
    match video_info(tool_dirs, browser, url).await {
        Ok(media) => {
            // A video shows the size of its default quality, a playlist its video count.
            let (title, size) = match &media {
                MediaInfo::Video {
                    title, qualities, ..
                } => {
                    let height = default_height(qualities);
                    let size = qualities
                        .iter()
                        .find(|quality| Some(quality.height) == height)
                        .and_then(|quality| quality.size);
                    (title.clone(), size)
                }
                MediaInfo::Playlist { title, entries } => {
                    (format!("{title} ({} videos)", entries.len()), None)
                }
            };
            LinkCheck {
                title: Some(title),
                size,
                media: Some(media),
                ..LinkCheck::new(url, EngineKind::Video)
            }
        }
        Err(error) => LinkCheck::failed(url, EngineKind::Video, &error),
    }
}

/// Locates `yt-dlp` off the async threads, then asks it about `url`.
///
/// # Errors
///
/// Returns an error when `yt-dlp` is missing, fails or sends details that cannot be read.
async fn video_info(
    tool_dirs: &[PathBuf],
    browser: Option<CookieBrowser>,
    url: &str,
) -> Result<MediaInfo, EngineError> {
    let dirs = tool_dirs.to_vec();
    let yt_dlp = tokio::task::spawn_blocking(move || locate_yt_dlp(&dirs)).await??;
    fetch_info(&yt_dlp, url, browser).await
}

/// Checks all links, at most [`MAX_PARALLEL_CHECKS`] at once.
///
/// Each result arrives with the index of its link. Dropping the receiver stops the
/// checks that have not ended.
pub fn spawn_checks(
    handle: &Handle,
    engine: Engine,
    torrents: TorrentEngine,
    tool_dirs: Vec<PathBuf>,
    browser: Option<CookieBrowser>,
    links: Vec<String>,
) -> mpsc::Receiver<(usize, LinkCheck)> {
    let (results, receiver) = mpsc::channel(links.len().max(1));
    handle.spawn(async move {
        let permits = Arc::new(Semaphore::new(MAX_PARALLEL_CHECKS));
        let tool_dirs: Arc<[PathBuf]> = tool_dirs.into();
        let mut tasks = JoinSet::new();
        for (index, url) in links.into_iter().enumerate() {
            let (engine, torrents, permits, results, tool_dirs) = (
                engine.clone(),
                torrents.clone(),
                Arc::clone(&permits),
                results.clone(),
                Arc::clone(&tool_dirs),
            );
            tasks.spawn(async move {
                // The semaphore is never closed, so a failed acquire cannot happen.
                let Ok(_permit) = permits.acquire_owned().await else {
                    return;
                };
                let check = check_link(&engine, &torrents, &tool_dirs, browser, &url).await;
                // A closed receiver means the dialog is gone, so the result is not needed.
                drop(results.send((index, check)).await);
            });
        }
        // Dropping the set aborts what is left when nobody listens any more.
        tokio::select! {
            () = results.closed() => {}
            () = async { while tasks.join_next().await.is_some() {} } => {}
        }
    });
    receiver
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use axum::extract::State;
    use axum::http::header::ACCEPT_RANGES;
    use axum::http::StatusCode;
    use axum::routing::get;
    use axum::Router;
    use tokio::net::TcpListener;

    use super::*;

    const MULTI_FILE: &[u8] = include_bytes!("torrent/fixtures/multi.torrent");

    fn torrents(dir: &tempfile::TempDir) -> TorrentEngine {
        TorrentEngine::local_only(dir.path().join("session"))
    }

    #[test]
    fn links_are_trimmed_and_deduplicated_in_order() {
        let text =
            "  https://a.example/1  \n\n\t\nhttps://b.example/2\r\nhttps://a.example/1\n   \n";
        assert_eq!(
            parse_links(text),
            ["https://a.example/1", "https://b.example/2"]
        );
        assert!(parse_links(" \n \n").is_empty());
    }

    #[derive(Default)]
    struct Load {
        in_flight: AtomicUsize,
        most: AtomicUsize,
    }

    async fn start_server() -> (SocketAddr, Arc<Load>) {
        let load = Arc::new(Load::default());
        let app = Router::new()
            .route(
                "/file/{n}",
                get(|State(load): State<Arc<Load>>| async move {
                    let now = load.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                    load.most.fetch_max(now, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(60)).await;
                    load.in_flight.fetch_sub(1, Ordering::SeqCst);
                    (StatusCode::OK, [(ACCEPT_RANGES, "bytes")], vec![7u8; 3000])
                }),
            )
            .route("/missing", get(|| async { StatusCode::NOT_FOUND }))
            .route("/pack.torrent", get(|| async { MULTI_FILE.to_vec() }))
            .route("/bad.torrent", get(|| async { "not a torrent" }))
            .with_state(Arc::clone(&load));
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            axum::serve(listener, app).await.expect("serve");
        });
        (addr, load)
    }

    #[tokio::test]
    async fn an_http_link_reports_name_size_resume_and_speed() {
        let (addr, _) = start_server().await;
        let engine = Engine::new().expect("engine");
        let dir = tempfile::tempdir().expect("temp dir");

        let check = check_link(
            &engine,
            &torrents(&dir),
            &[],
            None,
            &format!("http://{addr}/file/9"),
        )
        .await;

        assert_eq!(check.error, None);
        assert_eq!(check.engine, EngineKind::Http);
        assert_eq!(check.title.as_deref(), Some("9"));
        assert_eq!(check.size, Some(3000));
        assert_eq!(check.resumable, Some(true));
        let speed = check.speed.expect("speed");
        assert_eq!(speed.bytes, 3000);
        assert!(speed.eta_for(check.size).is_some() || speed.bytes_per_sec().is_none());
    }

    #[tokio::test]
    async fn a_failed_probe_shows_an_error() {
        let (addr, _) = start_server().await;
        let engine = Engine::new().expect("engine");
        let dir = tempfile::tempdir().expect("temp dir");

        let check = check_link(
            &engine,
            &torrents(&dir),
            &[],
            None,
            &format!("http://{addr}/missing"),
        )
        .await;

        assert_eq!(check.engine, EngineKind::Http);
        assert_eq!(
            check.error.as_deref(),
            Some("server replied with status 404")
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_torrent_url_reports_its_name_size_and_files() {
        let (addr, _) = start_server().await;
        let engine = Engine::new().expect("engine");
        let dir = tempfile::tempdir().expect("temp dir");

        let check = check_link(
            &engine,
            &torrents(&dir),
            &[],
            None,
            &format!("http://{addr}/pack.torrent"),
        )
        .await;

        assert_eq!(check.error, None);
        assert_eq!(check.engine, EngineKind::Torrent);
        assert_eq!(check.title.as_deref(), Some("pack"));
        assert_eq!(check.size, Some(16));
        assert_eq!(check.speed, None);
        let meta = check.torrent.expect("torrent info");
        assert_eq!(meta.files.len(), 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_broken_torrent_url_shows_an_error() {
        let (addr, _) = start_server().await;
        let engine = Engine::new().expect("engine");
        let dir = tempfile::tempdir().expect("temp dir");

        let check = check_link(
            &engine,
            &torrents(&dir),
            &[],
            None,
            &format!("http://{addr}/bad.torrent"),
        )
        .await;

        assert_eq!(check.engine, EngineKind::Torrent);
        assert!(check.error.is_some());
        assert_eq!(check.torrent, None);
    }

    #[test]
    fn a_slow_magnet_link_gets_a_clear_timeout_message() {
        let error = EngineError::TorrentTimeout { seconds: 60 };
        assert_eq!(
            error.to_string(),
            "The torrent info did not arrive within 60 seconds. Check the link and try again."
        );
    }

    #[tokio::test]
    async fn at_most_four_links_are_checked_at_once() {
        let (addr, load) = start_server().await;
        let links: Vec<String> = (0..12).map(|n| format!("http://{addr}/file/{n}")).collect();
        let total = links.len();

        let dir = tempfile::tempdir().expect("temp dir");
        let mut results = spawn_checks(
            &Handle::current(),
            Engine::new().expect("engine"),
            torrents(&dir),
            Vec::new(),
            None,
            links,
        );
        let mut seen = HashSet::new();
        while let Some((index, check)) = results.recv().await {
            assert_eq!(check.error, None);
            seen.insert(index);
        }

        assert_eq!(seen.len(), total);
        let most = load.most.load(Ordering::SeqCst);
        assert!((2..=MAX_PARALLEL_CHECKS).contains(&most), "most = {most}");
    }
}
