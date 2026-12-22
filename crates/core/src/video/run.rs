//! Running yt-dlp as a child process: start, read its output, stop and restart.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::process::Stdio;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, ChildStderr};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::args::build_args;
use super::constants::{PRIORITY_CHECK, STDERR_TAIL_LINES, YT_DLP};
use super::info::{cookie_error, error_line};
use super::process::tool_command;
use super::progress::parse_progress;
use super::types::{RunEnd, VideoArgs, VideoJobSpec, VideoTools};
use crate::bandwidth::{is_large_gap, Throttle, TotalCounter};
use crate::engine::{EngineError, ProgressEvent};
use crate::model::CookieBrowser;

/// Runs yt-dlp to the end, restarting it when the cap changes. Returns the final
/// file path it printed, if any.
///
/// # Errors
///
/// Returns an `EngineError` when yt-dlp is missing, cannot start, fails, or the job
/// is cancelled.
pub(super) async fn run_process(
    tools: &VideoTools,
    spec: &VideoJobSpec,
    events: mpsc::Sender<ProgressEvent>,
    cancel: &CancellationToken,
    throttle: &Throttle,
) -> Result<Option<PathBuf>, EngineError> {
    let mut counter = TotalCounter::default();
    loop {
        match run_once(tools, spec, &events, cancel, throttle, &mut counter).await? {
            RunEnd::Done(path) => return Ok(path),
            RunEnd::Restart => {}
        }
    }
}

/// Runs yt-dlp once. Ends on exit, on cancel, or when the priority moves far enough to need a new cap.
///
/// # Errors
///
/// Returns an `EngineError` when a tool is missing, yt-dlp fails, or the job is cancelled.
async fn run_once(
    tools: &VideoTools,
    spec: &VideoJobSpec,
    events: &mpsc::Sender<ProgressEvent>,
    cancel: &CancellationToken,
    throttle: &Throttle,
    counter: &mut TotalCounter,
) -> Result<RunEnd, EngineError> {
    let started_as = throttle.priority();
    let mut child = spawn_tool(tools, spec, throttle).await?;
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        stop_child(&mut child).await;
        return Err(tool_failed("its output could not be read"));
    };
    let stderr_tail = tokio::spawn(read_tail(stderr));
    let mut lines = BufReader::new(stdout).lines();
    let mut final_path = None;
    let mut check = tokio::time::interval(PRIORITY_CHECK);

    // Read output lines until the stream ends, watching for cancel and priority changes.
    loop {
        tokio::select! {
            () = cancel.cancelled() => {
                abort_run(&mut child, &stderr_tail).await;
                return Err(EngineError::Cancelled);
            }
            _ = check.tick() => {
                if is_large_gap(started_as, throttle.priority()) {
                    abort_run(&mut child, &stderr_tail).await;
                    return Ok(RunEnd::Restart);
                }
            }
            line = lines.next_line() => match line {
                Ok(Some(line)) => match parse_progress(&line) {
                    Some(event) => {
                        counter.feed(throttle, event.downloaded_bytes);
                        // A full queue drops one frame, and the next line sends a newer one.
                        drop(events.try_send(event));
                    }
                    None if !line.trim().is_empty() => {
                        final_path = Some(PathBuf::from(line.trim()));
                    }
                    None => {}
                },
                Ok(None) => break,
                Err(source) => {
                    abort_run(&mut child, &stderr_tail).await;
                    return Err(EngineError::Io { context: "read the yt-dlp output", source });
                }
            }
        }
    }
    finish_run(child, stderr_tail, final_path, spec.browser).await
}

/// Checks the tools and the save folder, then starts yt-dlp with piped output.
///
/// # Errors
///
/// Returns `EngineError::ToolMissing` when ffmpeg or yt-dlp is missing, and an I/O or start error otherwise.
async fn spawn_tool(
    tools: &VideoTools,
    spec: &VideoJobSpec,
    throttle: &Throttle,
) -> Result<Child, EngineError> {
    // Report a missing ffmpeg here, because yt-dlp would only fail late, while merging.
    if !tokio::fs::try_exists(&tools.ffmpeg).await.unwrap_or(false) {
        return Err(EngineError::ToolMissing("ffmpeg"));
    }
    tokio::fs::create_dir_all(&spec.save_dir)
        .await
        .map_err(|source| EngineError::Io {
            context: "create the save folder",
            source,
        })?;
    let args = build_args(&VideoArgs {
        url: &spec.url,
        save_dir: &spec.save_dir,
        ffmpeg_dir: tools.ffmpeg_dir(),
        options: &spec.options,
        browser: spec.browser,
        limit_rate: throttle.effective_cap(),
    });
    tool_command(&tools.yt_dlp)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|source| match source.kind() {
            std::io::ErrorKind::NotFound => EngineError::ToolMissing(YT_DLP),
            _ => EngineError::ToolStart {
                tool: YT_DLP,
                source,
            },
        })
}

/// Waits for yt-dlp to exit and turns its exit status into the result of the run.
///
/// # Errors
///
/// Returns an `EngineError` when waiting fails or yt-dlp exits with an error.
async fn finish_run(
    mut child: Child,
    stderr_tail: tokio::task::JoinHandle<String>,
    final_path: Option<PathBuf>,
    browser: Option<CookieBrowser>,
) -> Result<RunEnd, EngineError> {
    let status = child.wait().await.map_err(|source| EngineError::Io {
        context: "wait for yt-dlp",
        source,
    })?;
    let tail = stderr_tail.await.unwrap_or_default();
    if status.success() {
        return Ok(RunEnd::Done(final_path));
    }
    if let Some(error) = cookie_error(&tail, browser) {
        return Err(error);
    }
    let detail = if tail.trim().is_empty() {
        status.to_string()
    } else {
        error_line(&tail)
    };
    Err(tool_failed(&detail))
}

/// Builds the error for a yt-dlp run that failed.
fn tool_failed(message: &str) -> EngineError {
    EngineError::ToolFailed {
        tool: YT_DLP,
        message: message.to_owned(),
    }
}

/// Stops the child and the task that reads its stderr.
async fn abort_run(child: &mut Child, stderr_tail: &tokio::task::JoinHandle<String>) {
    stop_child(child).await;
    stderr_tail.abort();
}

/// Kills the process and reaps it, so no zombie is left.
async fn stop_child(child: &mut Child) {
    // The process may have just exited by itself, which is fine.
    drop(child.kill().await);
}

/// Returns the last lines yt-dlp wrote to stderr.
async fn read_tail(stderr: ChildStderr) -> String {
    let mut lines = BufReader::new(stderr).lines();
    let mut tail = VecDeque::with_capacity(STDERR_TAIL_LINES);
    while let Ok(Some(line)) = lines.next_line().await {
        if tail.len() == STDERR_TAIL_LINES {
            tail.pop_front();
        }
        tail.push_back(line);
    }
    tail.into_iter().collect::<Vec<_>>().join("\n")
}
