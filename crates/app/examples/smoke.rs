//! Dev-only smoke test: drives the real `Services` against the real internet, with a
//! temp data folder and a temp download folder. It is an example, so it never ships.
//!
//! Run `cargo run -p fetchstorm --example smoke`. Pass check letters to run only some,
//! for example `smoke a e`. The exit code is 1 when a check fails.
#![allow(dead_code, unused_imports)]

#[path = "../src/diagnostics.rs"]
mod diagnostics;
#[path = "../src/services/mod.rs"]
mod services;

use std::future::Future;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{Datelike, Timelike};
use fetchstorm_core::engine::Engine as HttpEngine;
use fetchstorm_core::model::{Download, Engine as EngineKind, Priority, Status, VideoOptions};
use fetchstorm_core::schedule::{Moment, Schedule, ScheduleAction, TimeOfDay};
use fetchstorm_core::store::Store;
use fetchstorm_core::torrent::TorrentMeta;
use fetchstorm_core::update;
use fetchstorm_core::video::{self, MediaInfo};
use services::{dev_tool_dirs, Services, StartedJob, TorrentRequest, VideoRequest};

/// Mirrors that serve a plain test file. The first one that answers is used.
const SMALL_FILES: [&str; 2] = [
    "https://proof.ovh.net/files/10Mb.dat",
    "https://ash-speed.hetzner.com/10MB.bin",
];
const BIG_FILES: [&str; 3] = [
    "https://proof.ovh.net/files/1Gb.dat",
    "https://ash-speed.hetzner.com/1GB.bin",
    "https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-6.6.tar.gz",
];
const VIDEO_URL: &str = "https://www.youtube.com/watch?v=aqz-KE-bpKQ";
/// Small public playlists. The first one that lists is used.
const PLAYLIST_URLS: [&str; 2] = [
    "https://www.youtube.com/playlist?list=PLbpi6ZahtOH6Ar_3GPy3workLyrNo3GGp",
    "https://www.youtube.com/playlist?list=PLSQl0a2vh4HC5feHa6Rc5c0wbRTx56nF7",
];
/// The free Sintel torrent that WebTorrent publishes.
const SINTEL_MAGNET: &str = "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel&tr=udp%3A%2F%2Ftracker.opentrackr.org%3A1337&tr=udp%3A%2F%2Fexplodie.org%3A6969&tr=udp%3A%2F%2Ftracker.leechers-paradise.org%3A6969&tr=udp%3A%2F%2Ftracker.coppersurfer.tk%3A6969&tr=udp%3A%2F%2Ftracker.empire-js.us%3A1337&tr=wss%3A%2F%2Ftracker.btorrent.xyz&tr=wss%3A%2F%2Ftracker.openwebtorrent.com&ws=https%3A%2F%2Fwebtorrent.io%2Ftorrents%2F&xs=https%3A%2F%2Fwebtorrent.io%2Ftorrents%2Fsintel.torrent";

/// The check pauses a download at about this share of its size.
const PAUSE_AT_PERCENT: u64 = 30;
/// A limit that keeps a 10 MB file busy long enough to pause it.
const SLOW_LIMIT: u64 = 1024 * 1024;
const POLL: Duration = Duration::from_millis(200);
const HTTP_TIMEOUT: Duration = Duration::from_secs(300);
const VIDEO_TIMEOUT: Duration = Duration::from_secs(600);
const TORRENT_META_TIMEOUT: Duration = Duration::from_secs(120);
const TORRENT_PROGRESS_TIMEOUT: Duration = Duration::from_secs(120);
const PRIORITY_WARM_UP: Duration = Duration::from_secs(6);
const PRIORITY_SETTLE: Duration = Duration::from_secs(15);
const PRIORITY_WINDOW: Duration = Duration::from_secs(10);

type Check = Result<String, String>;

/// Live numbers of one running job, fed from its progress events.
#[derive(Default)]
struct Live {
    downloaded: AtomicU64,
    total: AtomicU64,
}

fn watch(job: StartedJob) -> Arc<Live> {
    let live = Arc::new(Live::default());
    let shared = Arc::clone(&live);
    let StartedJob { mut events, .. } = job;
    tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            shared
                .downloaded
                .store(event.downloaded_bytes, Ordering::Relaxed);
            shared
                .total
                .store(event.total_bytes.unwrap_or(0), Ordering::Relaxed);
        }
    });
    live
}

fn new_services(data_dir: &Path) -> Result<Services, String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let store = Store::open(&data_dir.join("fetchstorm.db")).map_err(|e| e.to_string())?;
    Services::from_store(store, data_dir.join("torrent-session"))
}

fn row(services: &Services, id: i64) -> Result<Download, String> {
    services
        .list()?
        .into_iter()
        .find(|d| d.id == id)
        .ok_or_else(|| format!("row {id} is gone"))
}

async fn wait_for<F: Future<Output = Option<T>>, T>(
    what: &str,
    timeout: Duration,
    mut probe: impl FnMut() -> F,
) -> Result<T, String> {
    let started = Instant::now();
    loop {
        if let Some(value) = probe().await {
            return Ok(value);
        }
        if started.elapsed() > timeout {
            return Err(format!("timed out after {timeout:?} waiting for {what}"));
        }
        tokio::time::sleep(POLL).await;
    }
}

/// The first mirror that answers a probe, with its size.
async fn first_mirror(urls: &[&str]) -> Result<(String, u64), String> {
    let engine = HttpEngine::new().map_err(|e| e.to_string())?;
    let mut errors = Vec::new();
    for url in urls {
        match tokio::time::timeout(Duration::from_secs(20), engine.probe(url)).await {
            Ok(Ok(probe)) => match probe.total_bytes {
                Some(size) => return Ok(((*url).to_owned(), size)),
                None => errors.push(format!("{url}: no size")),
            },
            Ok(Err(error)) => errors.push(format!("{url}: {error}")),
            Err(_) => errors.push(format!("{url}: no answer in 20 s")),
        }
    }
    Err(errors.join("; "))
}

/// a. Download, pause at about 30 percent, restart the services, resume, compare sizes.
async fn check_http(root: &Path) -> Check {
    let (url, server_size) = first_mirror(&SMALL_FILES).await?;
    let data = root.join("a-data");
    let downloads = root.join("a-downloads");
    let services = new_services(&data)?;
    // A low limit keeps the file running long enough to pause it. It also uses the
    // global speed limit for real.
    services.save_speed_limit(Some(SLOW_LIMIT))?;
    services.add(&url, &downloads, None).await?;
    let id = services.list()?.first().map(|d| d.id).ok_or("no row")?;
    let job = services
        .start_queued()
        .await?
        .pop()
        .ok_or("nothing started")?;
    let live = watch(job);
    wait_for("30 percent", HTTP_TIMEOUT, || async {
        let (done, total) = (
            live.downloaded.load(Ordering::Relaxed),
            live.total.load(Ordering::Relaxed),
        );
        (total > 0 && done * 100 >= total * PAUSE_AT_PERCENT).then_some(())
    })
    .await?;
    services.pause(id).await?;
    let paused = row(&services, id)?;
    if paused.status != Status::Paused {
        return Err(format!("expected Paused, got {:?}", paused.status));
    }
    let at_pause = paused.downloaded_bytes;
    let part = downloads.join(format!("{}.part", paused.file_name));
    if !part.is_file() {
        return Err(format!("the part file {} is missing", part.display()));
    }
    drop(services);

    // A new Services on the same database is a restart of the app.
    let services = new_services(&data)?;
    let restored = row(&services, id)?;
    if restored.status != Status::Paused {
        return Err(format!("after the restart: {:?}", restored.status));
    }
    services.save_speed_limit(None)?;
    services.resume(id)?;
    services
        .start_queued()
        .await?
        .pop()
        .ok_or("nothing resumed")?;
    let done = wait_for("the download to complete", HTTP_TIMEOUT, || async {
        match row(&services, id) {
            Ok(r) if matches!(r.status, Status::Completed | Status::Failed) => Some(r),
            _ => None,
        }
    })
    .await?;
    if done.status != Status::Completed {
        return Err(format!("failed: {:?}", done.error));
    }
    let file = downloads.join(&done.file_name);
    let on_disk = std::fs::metadata(&file).map_err(|e| e.to_string())?.len();
    if on_disk != server_size {
        return Err(format!(
            "size {on_disk} on disk, {server_size} on the server"
        ));
    }
    Ok(format!(
        "{url}: paused at {} of {server_size} bytes, resumed after a restart, final size {on_disk} matches",
        at_pause
    ))
}

/// Bytes per second of two jobs over one window.
async fn rates(first: &Live, second: &Live) -> (f64, f64) {
    let before = (
        first.downloaded.load(Ordering::Relaxed),
        second.downloaded.load(Ordering::Relaxed),
    );
    let started = Instant::now();
    tokio::time::sleep(PRIORITY_WINDOW).await;
    let seconds = started.elapsed().as_secs_f64();
    (
        (first.downloaded.load(Ordering::Relaxed) - before.0) as f64 / seconds,
        (second.downloaded.load(Ordering::Relaxed) - before.1) as f64 / seconds,
    )
}

fn mb(rate: f64) -> String {
    format!("{:.2} MB/s", rate / 1e6)
}

/// b. Two downloads from one host, High against Low, then switched.
async fn check_priority(root: &Path) -> Check {
    // SMOKE_BIG_URL picks the file by hand, for a mirror that is slow or busy.
    let chosen = std::env::var("SMOKE_BIG_URL").ok();
    let (url, _) = match &chosen {
        Some(url) => first_mirror(&[url.as_str()]).await?,
        None => first_mirror(&BIG_FILES).await?,
    };
    let downloads = root.join("b-downloads");
    let services = new_services(&root.join("b-data"))?;
    services.add(&url, &downloads, None).await?;
    services.add(&url, &downloads, None).await?;
    let ids: Vec<i64> = services.list()?.iter().map(|d| d.id).collect();
    let [first, second] = ids[..] else {
        return Err(format!("expected two rows, got {}", ids.len()));
    };
    services.save_priority(first, Priority::High)?;
    services.save_priority(second, Priority::Low)?;
    let mut lives = std::collections::HashMap::new();
    for job in services.start_queued().await? {
        lives.insert(job.id, watch(job));
    }
    let (Some(a), Some(b)) = (lives.get(&first), lives.get(&second)) else {
        return Err("both downloads must run at once".to_owned());
    };
    // A line every two seconds on stderr shows how the two downloads move.
    let (watch_a, watch_b) = (Arc::clone(a), Arc::clone(b));
    let ticker = tokio::spawn(async move {
        let started = Instant::now();
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            eprintln!(
                "  b {:>3}s: first {} KB, second {} KB",
                started.elapsed().as_secs(),
                watch_a.downloaded.load(Ordering::Relaxed) / 1000,
                watch_b.downloaded.load(Ordering::Relaxed) / 1000
            );
        }
    });
    tokio::time::sleep(PRIORITY_WARM_UP).await;
    let (high, low) = rates(a, b).await;
    let first_report = format!("High {} vs Low {}", mb(high), mb(low));

    services.save_priority(first, Priority::Low)?;
    services.save_priority(second, Priority::High)?;
    tokio::time::sleep(PRIORITY_SETTLE).await;
    let (now_low, now_high) = rates(a, b).await;
    let second_report = format!(
        "after the switch High {} vs Low {}",
        mb(now_high),
        mb(now_low)
    );

    ticker.abort();
    let mut states = Vec::new();
    for id in [first, second] {
        let download = row(&services, id)?;
        states.push(format!("{:?} {:?}", download.status, download.error));
        services.delete(&download).await?;
    }
    let ratio = |high: f64, low: f64| if low > 0.0 { high / low } else { f64::INFINITY };
    Ok(format!(
        "{url}: {first_report} (x{:.1}); {second_report} (x{:.1}); rows at the end: {states:?}",
        ratio(high, low),
        ratio(now_high, now_low)
    ))
}

fn ffprobe_ok(file: &Path) -> Result<String, String> {
    let tool = dev_tool_dirs()
        .into_iter()
        .map(|dir| dir.join("ffprobe"))
        .find(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("ffprobe"));
    let output = Command::new(tool)
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration:stream=codec_name",
            "-of",
            "csv=p=0",
        ])
        .arg(file)
        .output()
        .map_err(|e| format!("cannot run ffprobe: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout).replace('\n', " "))
}

/// c. A short video as MP3 at 128 kbps, and the MP4 quality listing.
async fn check_video(root: &Path) -> Check {
    let dirs = dev_tool_dirs();
    let yt_dlp = video::locate_yt_dlp(&dirs).map_err(|e| e.to_string())?;
    let info = video::fetch_info(&yt_dlp, VIDEO_URL, None)
        .await
        .map_err(|e| e.to_string())?;
    let MediaInfo::Video {
        title, qualities, ..
    } = info
    else {
        return Err("the link is not a single video".to_owned());
    };
    let has_360 = qualities.iter().any(|q| q.height == 360);
    let heights: Vec<u32> = qualities.iter().map(|q| q.height).collect();

    let downloads = root.join("c-downloads");
    let services = new_services(&root.join("c-data"))?;
    let mp3 = VideoRequest {
        url: VIDEO_URL.to_owned(),
        title: title.clone(),
        size: None,
        options: VideoOptions::Mp3 { audio_kbps: 128 },
    };
    services.add_video(&mp3, &downloads).await?;
    let id = services.list()?.first().map(|d| d.id).ok_or("no row")?;
    let job = services
        .start_queued()
        .await?
        .pop()
        .ok_or("nothing started")?;
    let _live = watch(job);
    let done = wait_for("the MP3", VIDEO_TIMEOUT, || async {
        match row(&services, id) {
            Ok(r) if matches!(r.status, Status::Completed | Status::Failed) => Some(r),
            _ => None,
        }
    })
    .await?;
    if done.status != Status::Completed {
        return Err(format!("MP3 failed: {:?}", done.error));
    }
    let file = downloads.join(&done.file_name);
    let size = std::fs::metadata(&file)
        .map_err(|e| format!("{}: {e}", file.display()))?
        .len();
    let probed = ffprobe_ok(&file)?;
    Ok(format!(
        "\"{title}\" MP3 128k ok ({size} bytes, ffprobe: {probed}); MP4 qualities {heights:?}, 360p listed: {has_360}"
    ))
}

/// d. The Sintel magnet: metadata loads, progress goes above 0, cancel and delete.
async fn check_torrent(root: &Path) -> Check {
    let downloads = root.join("d-downloads");
    let services = new_services(&root.join("d-data"))?;
    let mut results = services.check_links(vec![SINTEL_MAGNET.to_owned()]);
    let (_, found) = tokio::time::timeout(TORRENT_META_TIMEOUT, results.recv())
        .await
        .map_err(|_| "the metadata did not load in 2 minutes".to_owned())?
        .ok_or("no check result")?;
    if let Some(error) = found.error {
        return Err(format!("metadata: {error}"));
    }
    let meta: TorrentMeta = found.torrent.ok_or("no torrent info")?;
    let files = (0..meta.files.len()).collect();
    let name = meta.name.clone();
    let file_count = meta.files.len();
    let size = meta.total_bytes;
    services
        .add_torrent(
            &TorrentRequest {
                source: SINTEL_MAGNET.to_owned(),
                meta,
                files,
            },
            &downloads,
        )
        .await?;
    let id = services.list()?.first().map(|d| d.id).ok_or("no row")?;
    let job = services
        .start_queued()
        .await?
        .pop()
        .ok_or("nothing started")?;
    let live = watch(job);
    let progress = wait_for("progress above 0", TORRENT_PROGRESS_TIMEOUT, || async {
        let done = live.downloaded.load(Ordering::Relaxed);
        (done > 0).then_some(done)
    })
    .await;
    let download = row(&services, id)?;
    let deleted = services.delete(&download).await;
    // The files of a torrent stay on delete, so the smoke test removes them itself.
    drop(std::fs::remove_dir_all(&downloads));
    let progress = progress?;
    deleted?;
    if !services.list()?.is_empty() {
        return Err("the row is still listed after the delete".to_owned());
    }
    Ok(format!(
        "\"{name}\": {file_count} files, {size} bytes, progress reached {progress} bytes, cancelled and deleted"
    ))
}

/// e. A playlist listing, the scheduler decision now, and the update check.
async fn check_misc(root: &Path) -> Check {
    let services = new_services(&root.join("e-data"))?;
    let mut notes = Vec::new();

    let mut listed = None;
    let mut errors = Vec::new();
    for url in PLAYLIST_URLS {
        let mut results = services.check_links(vec![url.to_owned()]);
        let Some((_, found)) = results.recv().await else {
            continue;
        };
        match (found.media, found.error) {
            (Some(MediaInfo::Playlist { title, entries }), _) => {
                listed = Some(format!(
                    "playlist \"{title}\" lists {} videos",
                    entries.len()
                ));
                break;
            }
            (_, error) => errors.push(format!("{url}: {error:?}")),
        }
    }
    notes.push(listed.ok_or_else(|| format!("no playlist listed: {}", errors.join("; ")))?);

    let now = chrono::Local::now();
    let minutes = u16::try_from(now.hour() * 60 + now.minute()).map_err(|e| e.to_string())?;
    let time = TimeOfDay::from_minutes(minutes).ok_or("bad time")?;
    let moment = Moment {
        weekday: u8::try_from(now.weekday().num_days_from_monday()).map_err(|e| e.to_string())?,
        time,
    };
    let idle = services.schedule().due_action(moment);
    services.save_schedule(&Schedule {
        start_enabled: true,
        start: time,
        ..Schedule::default()
    })?;
    let due = services.schedule().due_action(moment);
    if idle.is_some() || due != Some(ScheduleAction::Start) {
        return Err(format!("scheduler: default {idle:?}, start at now {due:?}"));
    }
    notes.push("scheduler: nothing by default, Start when set to now".to_owned());

    services.check_for_update(update::LATEST_RELEASE_URL).await;
    let offered = services.pending_update().map(|r| r.version.to_string());
    notes.push(format!(
        "update check returned silently, offered: {offered:?}"
    ));
    Ok(notes.join("; "))
}

#[tokio::main]
async fn main() {
    let wanted: Vec<String> = std::env::args().skip(1).collect();
    let run = |letter: &str| wanted.is_empty() || wanted.iter().any(|w| w == letter);
    let root = match tempfile::tempdir() {
        Ok(root) => root,
        Err(error) => {
            eprintln!("cannot create the temp folder: {error}");
            std::process::exit(2);
        }
    };
    let path = root.path();
    let mut results: Vec<(&str, Check)> = Vec::new();
    if run("a") {
        results.push(("a http pause/restart/resume", check_http(path).await));
    }
    if run("b") {
        results.push(("b priority", check_priority(path).await));
    }
    if run("c") {
        results.push(("c video", check_video(path).await));
    }
    if run("d") {
        results.push(("d torrent", check_torrent(path).await));
    }
    if run("e") {
        results.push(("e links/scheduler/update", check_misc(path).await));
    }
    let mut failed = false;
    for (name, result) in &results {
        match result {
            Ok(detail) => println!("PASS {name}: {detail}"),
            Err(detail) => {
                failed = true;
                println!("FAIL {name}: {detail}");
            }
        }
    }
    // The temp folder holds every downloaded test file, and goes away here.
    drop(root);
    if failed {
        std::process::exit(1);
    }
}
