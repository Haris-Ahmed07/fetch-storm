//! One video download as a background task that reports to the store.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::constants::{FALLBACK_NAME, FORBIDDEN_NAME_CHARS};
use super::retag::retag_audio;
use super::run::run_process;
use super::tracks::check_tracks;
use super::types::{VideoJob, VideoJobSpec, VideoTools};
use crate::bandwidth::Throttle;
use crate::constants::{EVENT_QUEUE, STORE_INTERVAL};
use crate::engine::{store_call, EngineError, ProgressEvent, RunningJob, SharedStore};
use crate::job_report::{record_active_time, record_outcome, save_progress, Completion};
use crate::model::{Status, VideoOptions};

/// Returns the name shown in the list before yt-dlp tells the real one.
/// It is never used as a path, but it must still not look like one.
#[must_use]
pub fn planned_name(title: &str, options: &VideoOptions) -> String {
    let clean: String = title
        .chars()
        .map(|c| {
            if c.is_control() || FORBIDDEN_NAME_CHARS.contains(&c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim().trim_matches('.');
    let base = if clean.is_empty() {
        FALLBACK_NAME
    } else {
        clean
    };
    format!("{base}.{}", options.extension())
}

/// Marks the download as running, then runs yt-dlp on the given runtime.
///
/// Like `spawn_job`, the task writes progress and the final status to the store.
/// A cancelled job kills yt-dlp and writes no status, so the caller decides it.
/// `--continue` makes the next start pick up the `.part` file.
///
/// yt-dlp reads its speed limit only when it starts. So the job starts it with the
/// cap of the throttle, and starts it again when the priority moves between High
/// and Low, which is when the cap would be far off.
///
/// # Errors
///
/// Returns an error when the store cannot mark the row as running. Failures
/// while downloading go to the store, not here.
pub async fn spawn_video_job(
    handle: &Handle,
    tools: VideoTools,
    store: SharedStore,
    id: i64,
    spec: VideoJobSpec,
    cancel: CancellationToken,
    throttle: Arc<Throttle>,
) -> Result<RunningJob, EngineError> {
    store_call(handle, &store, move |s| {
        s.update_status(id, Status::Downloading, None)
    })
    .await?;
    let (ui_events, events) = mpsc::channel(EVENT_QUEUE);
    let job = VideoJob {
        handle: handle.clone(),
        store,
        id,
    };
    let task = handle.spawn(job.run(tools, spec, cancel, ui_events, throttle));
    Ok(RunningJob { events, task })
}

impl VideoJob {
    /// Runs yt-dlp, forwards its progress, and writes the outcome to the store.
    async fn run(
        self,
        tools: VideoTools,
        spec: VideoJobSpec,
        cancel: CancellationToken,
        ui_events: mpsc::Sender<ProgressEvent>,
        throttle: Arc<Throttle>,
    ) {
        let started = Instant::now();
        let (events_tx, mut events_rx) = mpsc::channel(EVENT_QUEUE);
        let planned_name = spec.planned_name.clone();
        let process = run_process(&tools, &spec, events_tx, &cancel, &throttle);
        tokio::pin!(process);

        let mut last_saved = Instant::now();
        let mut latest: Option<ProgressEvent> = None;
        // Forward every event to the UI and save one to the store every few seconds.
        let result = loop {
            tokio::select! {
                result = &mut process => break result,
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
        // Keep the newest event that arrived before the process ended.
        while let Ok(event) = events_rx.try_recv() {
            latest = Some(event);
        }
        record_active_time(&self.handle, &self.store, self.id, started).await;
        self.record_outcome(&planned_name, latest, result, (&tools, &spec.options))
            .await;
    }

    /// Writes the byte counts of an event to the row.
    async fn save_progress(&self, event: &ProgressEvent) {
        save_progress(&self.handle, &self.store, self.id, event).await;
    }

    /// Saves the last progress, then writes the final name and status to the row.
    async fn record_outcome(
        &self,
        planned_name: &str,
        latest: Option<ProgressEvent>,
        result: Result<Option<PathBuf>, EngineError>,
        picked: (&VideoTools, &VideoOptions),
    ) {
        if let Some(event) = &latest {
            self.save_progress(event).await;
        }
        let result = match result {
            Ok(final_path) => Ok(completion(planned_name, final_path.as_deref(), picked).await),
            Err(error) => Err(error),
        };
        record_outcome(&self.handle, &self.store, self.id, result).await;
    }
}

/// Reads the final name and size from the file yt-dlp printed, and checks its tracks.
async fn completion(
    planned_name: &str,
    final_path: Option<&Path>,
    (tools, options): (&VideoTools, &VideoOptions),
) -> Completion {
    // Name the audio tracks first, so the size and the check see the final file.
    if let Some(path) = final_path {
        retag_audio(tools, path, options).await;
    }
    let name = final_path
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| name != planned_name);
    let size = match final_path {
        Some(path) => tokio::fs::metadata(path).await.ok().map(|m| m.len()),
        None => None,
    };
    let notice = match final_path {
        Some(path) => check_tracks(tools, path, options).await,
        None => None,
    };
    Completion { name, size, notice }
}

#[cfg(test)]
mod name_tests {
    use super::*;

    #[test]
    fn the_planned_name_is_safe_and_has_the_right_extension() {
        let mp4 = VideoOptions::Mp4 {
            max_height: None,
            subtitles: None,
            audio: crate::model::AudioChoice::Default,
        };
        let mp3 = VideoOptions::Mp3 { audio_kbps: 192 };
        assert_eq!(planned_name("A: B/C", &mp4), "A_ B_C.mp4");
        assert_eq!(planned_name("  ..  ", &mp3), "video.mp3");
        assert_eq!(planned_name("..\\..\\x", &mp3), "_.._x.mp3");
    }
}
