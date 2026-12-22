//! Running a [`DownloadPlan`]: preparing the part file, supervising workers and finishing.

use std::path::Path;
use std::sync::Arc;

use reqwest::Client;
use tokio::fs::{self, OpenOptions};
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use super::constants::REPORT_INTERVAL;
use super::error::{io_error, EngineError};

use super::link::validate_url;
use super::progress::Reporter;
use super::reserve::{file_name_lossy, next_free_path, part_path};
use super::segments::{plan_segments, single_segment, SharedProgress};
use super::types::{DownloadPlan, Finished, ProgressEvent};
use super::worker::{run_segment, WorkerContext};
use crate::bandwidth::Throttle;
use crate::model::Download;
use crate::store::ResumeState;

impl DownloadPlan {
    /// Returns the name of the final file, or an empty string when the path has none.
    #[must_use]
    pub fn file_name(&self) -> String {
        file_name_lossy(&self.final_path).unwrap_or_default()
    }

    /// Rebuilds the plan of a stored download from its saved resume state.
    ///
    /// Saved progress is dropped when the part file is gone, since those bytes no
    /// longer exist. This reads the file system, so call it from `spawn_blocking`.
    ///
    /// # Errors
    ///
    /// Returns an error when the stored link is not a valid `http` or `https` link.
    pub fn from_saved(download: &Download, state: ResumeState) -> Result<Self, EngineError> {
        let final_path = download.save_dir.join(&download.file_name);
        let part_path = part_path(&final_path);
        let mut segments = if state.segments.is_empty() {
            plan_segments(download.total_bytes, false, 1)
        } else {
            state.segments
        };
        if !part_path.is_file() {
            for segment in &mut segments {
                segment.downloaded = 0;
            }
        }
        Ok(Self {
            url: validate_url(&download.url)?,
            part_path,
            final_path,
            total_bytes: download.total_bytes,
            segments,
            validator: state.validator,
            checksum: download.checksum.clone(),
        })
    }

    /// Returns `true` when the plan has more than one segment.
    fn is_multipart(&self) -> bool {
        self.segments.len() > 1
    }

    /// Returns the same plan as one stream, for servers that ignore `Range` requests.
    pub(super) fn as_single_stream(&self) -> Self {
        Self {
            segments: vec![single_segment(self.total_bytes)],
            ..self.clone()
        }
    }
}

/// Runs a plan to the end.
///
/// # Errors
///
/// Returns the first worker failure, a size mismatch or a file error.
pub(super) async fn run(
    client: &Client,
    plan: &DownloadPlan,
    events: &mpsc::Sender<ProgressEvent>,
    cancel: &CancellationToken,
    notice: Option<&'static str>,
    throttle: &Arc<Throttle>,
) -> Result<Finished, EngineError> {
    prepare_part_file(plan).await?;
    // One shared set of counters feeds both the workers and the reporter.
    let progress = Arc::new(SharedProgress::new(&plan.segments));
    // Child token: a failed worker stops its siblings without cancelling the caller.
    let stop = cancel.child_token();
    let context = Arc::new(WorkerContext {
        client: client.clone(),
        url: plan.url.clone(),
        part_path: plan.part_path.clone(),
        total_bytes: plan.total_bytes,
        validator: plan.validator.clone(),
        progress: Arc::clone(&progress),
        multipart: plan.is_multipart(),
        stop: stop.clone(),
        throttle: Arc::clone(throttle),
    });
    // One task per segment.
    let mut workers = JoinSet::new();
    for index in 0..plan.segments.len() {
        workers.spawn(run_segment(Arc::clone(&context), index));
    }

    let mut reporter = Reporter::new(plan.total_bytes, plan.validator.clone(), notice, events);
    let failure = supervise(&mut workers, &progress, &mut reporter, &stop).await;
    // One last event so the saved progress matches the part file.
    reporter.report(&progress);
    match failure {
        Some(error) => Err(error),
        None => finish(plan, &progress).await,
    }
}

/// Waits for all workers, sends progress ticks, and returns the first failure.
async fn supervise(
    workers: &mut JoinSet<Result<(), EngineError>>,
    progress: &SharedProgress,
    reporter: &mut Reporter<'_>,
    stop: &CancellationToken,
) -> Option<EngineError> {
    let mut first_failure = None;
    let mut ticker = tokio::time::interval(REPORT_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = ticker.tick() => reporter.report(progress),
            joined = workers.join_next() => match joined {
                None => return first_failure,
                Some(result) => {
                    let outcome = result.map_err(EngineError::from).and_then(|inner| inner);
                    if let Err(error) = outcome {
                        stop.cancel();
                        first_failure.get_or_insert(error);
                    }
                }
            },
        }
    }
}

/// Creates or reopens the part file, and preallocates it for a multi-segment plan.
///
/// # Errors
///
/// Returns an error when the disk is too small or the file cannot be created.
async fn prepare_part_file(plan: &DownloadPlan) -> Result<(), EngineError> {
    ensure_free_space(plan).await?;
    let fresh = plan.segments.iter().all(|segment| segment.downloaded == 0);
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(fresh)
        .open(&plan.part_path)
        .await
        .map_err(io_error("create the part file"))?;
    if let (true, Some(total)) = (plan.is_multipart(), plan.total_bytes) {
        // Preallocating lets every segment write at its own offset.
        file.set_len(total)
            .await
            .map_err(io_error("allocate the part file"))?;
    }
    Ok(())
}

/// Fails early, before a large file is preallocated on a disk that cannot hold it.
///
/// # Errors
///
/// Returns [`EngineError::NotEnoughSpace`] when the free space is below the bytes still needed.
async fn ensure_free_space(plan: &DownloadPlan) -> Result<(), EngineError> {
    let Some(total) = plan.total_bytes else {
        return Ok(());
    };
    let already: u64 = plan.segments.iter().map(|segment| segment.downloaded).sum();
    let dir = plan
        .part_path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let available = tokio::task::spawn_blocking(move || fs4::available_space(dir)).await;
    // Some file systems cannot report free space, and that must not block the download.
    match available {
        Ok(Ok(available)) => check_space(total.saturating_sub(already), available),
        _ => Ok(()),
    }
}

/// Compares the bytes still needed with the free space.
///
/// # Errors
///
/// Returns [`EngineError::NotEnoughSpace`] when `needed` is more than `available`.
fn check_space(needed: u64, available: u64) -> Result<(), EngineError> {
    if needed > available {
        return Err(EngineError::NotEnoughSpace { needed, available });
    }
    Ok(())
}

/// Verifies the sizes, picks a free final name and renames the part file.
///
/// # Errors
///
/// Returns [`EngineError::SizeMismatch`] when the sizes differ, or a file error.
async fn finish(plan: &DownloadPlan, progress: &SharedProgress) -> Result<Finished, EngineError> {
    let downloaded = progress.downloaded_total();
    if let Some(expected) = plan.total_bytes {
        let on_disk = fs::metadata(&plan.part_path)
            .await
            .map_err(io_error("read the part file size"))?
            .len();
        // The preallocated file always has the full size, so the byte counter matters too.
        if downloaded != expected || on_disk != expected {
            return Err(EngineError::SizeMismatch {
                expected,
                actual: downloaded.min(on_disk),
            });
        }
    }
    // Never overwrite a file that appeared while the download ran.
    let final_path = if fs::try_exists(&plan.final_path).await.unwrap_or(false) {
        next_free_path(&plan.final_path)?
    } else {
        plan.final_path.clone()
    };
    fs::rename(&plan.part_path, &final_path)
        .await
        .map_err(io_error("rename the part file"))?;
    Ok(Finished {
        bytes: downloaded,
        final_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_check_compares_needed_and_free() {
        assert!(check_space(100, 100).is_ok());
        assert!(matches!(
            check_space(101, 100),
            Err(EngineError::NotEnoughSpace {
                needed: 101,
                available: 100
            })
        ));
    }
}
