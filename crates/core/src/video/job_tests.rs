//! Tests of the video job against shell scripts that stand in for yt-dlp.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use super::constants::PRIORITY_CHECK;
use super::job::spawn_video_job;
use super::test_support::write_script;
use super::types::{VideoJobSpec, VideoTools};
use crate::bandwidth::Throttle;
use crate::engine::{lock_store, RunningJob, SharedStore};
use crate::model::{
    CookieBrowser, Engine as EngineKind, NewDownload, Priority, Status, VideoOptions,
};
use crate::store::Store;

struct Fixture {
    dir: tempfile::TempDir,
    store: SharedStore,
    id: i64,
}

fn fixture() -> Fixture {
    let store = Store::open_in_memory().expect("store");
    let id = store
        .insert(&NewDownload {
            url: "https://youtu.be/abc".to_owned(),
            file_name: "Planned.mp4".to_owned(),
            save_dir: PathBuf::from("/tmp"),
            total_bytes: None,
            priority: Priority::Normal,
            engine: EngineKind::Video,
            video: Some(VideoOptions::Mp4 {
                max_height: None,
                subtitles: None,
                audio: crate::model::AudioChoice::Default,
            }),
            torrent: None,
            created_at: 1,
            checksum: None,
        })
        .expect("insert");
    Fixture {
        dir: tempfile::tempdir().expect("temp dir"),
        store: Arc::new(Mutex::new(store)),
        id,
    }
}

impl Fixture {
    fn tools(&self, yt_dlp_body: &str) -> VideoTools {
        let ffmpeg = write_script(self.dir.path(), "ffmpeg", "exit 0");
        VideoTools {
            yt_dlp: write_script(self.dir.path(), "yt-dlp", yt_dlp_body),
            ffmpeg,
        }
    }

    fn spec(&self) -> VideoJobSpec {
        VideoJobSpec {
            url: "https://youtu.be/abc".to_owned(),
            save_dir: self.dir.path().join("saved"),
            planned_name: "Planned.mp4".to_owned(),
            options: VideoOptions::Mp4 {
                max_height: None,
                subtitles: None,
                audio: crate::model::AudioChoice::Default,
            },
            browser: None,
        }
    }

    async fn start(&self, tools: VideoTools, cancel: CancellationToken) -> RunningJob {
        self.start_with(tools, cancel, Throttle::unlimited()).await
    }

    async fn start_with(
        &self,
        tools: VideoTools,
        cancel: CancellationToken,
        throttle: Arc<Throttle>,
    ) -> RunningJob {
        spawn_video_job(
            &Handle::current(),
            tools,
            Arc::clone(&self.store),
            self.id,
            self.spec(),
            cancel,
            throttle,
        )
        .await
        .expect("spawn")
    }

    fn row(&self) -> crate::model::Download {
        lock_store(&self.store).list().expect("list").remove(0)
    }
}

#[tokio::test]
async fn a_finished_job_saves_the_final_name_and_completes() {
    let fixture = fixture();
    let out = fixture
        .dir
        .path()
        .join("saved")
        .join("Real Title [abc].mp4");
    // The fake tool prints progress, creates the file and prints its path last.
    let tools = fixture.tools(&format!(
        "echo 'SGPROG 100 1000 NA 50.0 18'\n\
         echo 'SGPROG 1000 1000 NA 100.0 0'\n\
         printf 'video-bytes' > '{path}'\n\
         echo '{path}'",
        path = out.display()
    ));

    let mut job = fixture.start(tools, CancellationToken::new()).await;
    let mut events = Vec::new();
    while let Some(event) = job.events.recv().await {
        events.push(event);
    }
    job.task.await.expect("task");

    assert!(out.is_file());
    assert!(!events.is_empty());
    assert!(events.iter().all(|e| e.total_bytes == Some(1000)));
    let row = fixture.row();
    assert_eq!(row.status, Status::Completed);
    assert_eq!(row.file_name, "Real Title [abc].mp4");
    assert_eq!(row.downloaded_bytes, 11);
}

#[tokio::test]
async fn a_failing_tool_marks_the_row_failed_with_its_error() {
    let fixture = fixture();
    let tools = fixture.tools("echo 'ERROR: Video unavailable' >&2\nexit 1");

    let job = fixture.start(tools, CancellationToken::new()).await;
    job.task.await.expect("task");

    let row = fixture.row();
    assert_eq!(row.status, Status::Failed);
    assert_eq!(
        row.error.as_deref(),
        Some("yt-dlp failed: Video unavailable")
    );
}

#[tokio::test]
async fn missing_tools_give_a_clear_error_on_the_row() {
    let fixture = fixture();
    let mut tools = fixture.tools("exit 0");
    tools.yt_dlp = fixture.dir.path().join("gone");
    let job = fixture.start(tools, CancellationToken::new()).await;
    job.task.await.expect("task");
    assert_eq!(
        fixture.row().error.as_deref(),
        Some("yt-dlp was not found. Reinstall FetchStorm or put yt-dlp next to the app.")
    );

    let mut tools = fixture.tools("exit 0");
    tools.ffmpeg = fixture.dir.path().join("gone");
    let job = fixture.start(tools, CancellationToken::new()).await;
    job.task.await.expect("task");
    assert_eq!(
        fixture.row().error.as_deref(),
        Some("ffmpeg was not found. Reinstall FetchStorm or put ffmpeg next to the app.")
    );
}

#[tokio::test]
async fn an_unreadable_browser_login_fails_the_row_with_the_browser_name() {
    let fixture = fixture();
    let tools = fixture.tools("echo 'ERROR: could not find firefox cookies database' >&2\nexit 1");
    let spec = VideoJobSpec {
        browser: Some(CookieBrowser::Firefox),
        ..fixture.spec()
    };

    let job = spawn_video_job(
        &Handle::current(),
        tools,
        Arc::clone(&fixture.store),
        fixture.id,
        spec,
        CancellationToken::new(),
        Throttle::unlimited(),
    )
    .await
    .expect("spawn");
    job.task.await.expect("task");

    let row = fixture.row();
    assert_eq!(row.status, Status::Failed);
    assert!(row
        .error
        .as_deref()
        .is_some_and(|text| text.starts_with("Cannot read the Firefox login.")));
}

fn process_exists(pid: &str) -> bool {
    std::process::Command::new("kill")
        .args(["-0", pid])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[tokio::test]
async fn cancelling_kills_the_child_and_keeps_the_status_for_the_caller() {
    let fixture = fixture();
    let pid_file = fixture.dir.path().join("pid");
    // `exec` keeps the same process id, so the sleep is the child we kill.
    let tools = fixture.tools(&format!(
        "echo $$ > '{}'\necho 'SGPROG 1 1000 NA 1 1'\nexec sleep 30",
        pid_file.display()
    ));
    let cancel = CancellationToken::new();

    let mut job = fixture.start(tools, cancel.clone()).await;
    // Wait for the first progress line, so the child certainly runs.
    assert!(job.events.recv().await.is_some());
    let pid = std::fs::read_to_string(&pid_file).expect("pid file");
    let pid = pid.trim();
    assert!(process_exists(pid));

    cancel.cancel();
    job.task.await.expect("task");

    assert!(!process_exists(pid));
    assert_eq!(fixture.row().status, Status::Downloading);
}

/// A fake yt-dlp that logs its arguments, reports progress and then waits.
fn logging_tools(fixture: &Fixture) -> (VideoTools, PathBuf) {
    let log = fixture.dir.path().join("args.log");
    let tools = fixture.tools(&format!(
        "echo \"$@\" >> '{}'\necho 'SGPROG 1 1000 NA 1 1'\nexec sleep 30",
        log.display()
    ));
    (tools, log)
}

async fn wait_for_runs(log: &Path, runs: usize) -> Vec<String> {
    for _ in 0..200 {
        let lines: Vec<String> = std::fs::read_to_string(log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        if lines.len() >= runs {
            return lines;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("yt-dlp did not start {runs} times");
}

#[tokio::test]
async fn a_swing_between_high_and_low_restarts_yt_dlp_with_the_new_limit() {
    let fixture = fixture();
    let (tools, log) = logging_tools(&fixture);
    let throttle = Throttle::new(Priority::High);
    let cancel = CancellationToken::new();

    let job = fixture
        .start_with(tools, cancel.clone(), Arc::clone(&throttle))
        .await;
    let first = wait_for_runs(&log, 1).await;
    assert!(!first[0].contains("--limit-rate"));

    throttle.set_priority(Priority::Low);
    throttle.set_cap(Some(50_000));
    let runs = wait_for_runs(&log, 2).await;

    assert!(runs[1].contains("--limit-rate 50000"), "{}", runs[1]);
    cancel.cancel();
    job.task.await.expect("task");
    assert_eq!(fixture.row().status, Status::Downloading);
}

#[tokio::test]
async fn a_small_priority_change_does_not_restart_yt_dlp() {
    let fixture = fixture();
    let (tools, log) = logging_tools(&fixture);
    let throttle = Throttle::new(Priority::Normal);
    let cancel = CancellationToken::new();

    let job = fixture
        .start_with(tools, cancel.clone(), Arc::clone(&throttle))
        .await;
    wait_for_runs(&log, 1).await;
    throttle.set_priority(Priority::Low);
    tokio::time::sleep(PRIORITY_CHECK * 4).await;

    assert_eq!(wait_for_runs(&log, 1).await.len(), 1);
    cancel.cancel();
    job.task.await.expect("task");
}

#[tokio::test]
async fn dropping_the_job_kills_the_child() {
    let fixture = fixture();
    let pid_file = fixture.dir.path().join("pid");
    let tools = fixture.tools(&format!(
        "echo $$ > '{}'\necho 'SGPROG 1 1000 NA 1 1'\nexec sleep 30",
        pid_file.display()
    ));

    let mut job = fixture.start(tools, CancellationToken::new()).await;
    assert!(job.events.recv().await.is_some());
    let pid = std::fs::read_to_string(&pid_file).expect("pid file");
    let pid = pid.trim().to_owned();

    job.task.abort();
    drop(job.task.await);

    // The kill happens when the task is dropped, so poll briefly.
    for _ in 0..50 {
        if !process_exists(&pid) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the child is still running");
}
