//! The [`Engine`] entry points: probe, prepare and download.

use std::path::Path;
use std::sync::Arc;

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::constants::{
    CHANGED_NOTICE, DEFAULT_SEGMENTS, MAX_SEGMENTS, MIN_SEGMENTS, NOT_RESUMABLE_NOTICE,
};
use super::error::{self, EngineError};
use super::link::validate_url;
use super::reserve::{part_path, reserve_path};
use super::segments::plan_segments;
use super::types::{DownloadPlan, Engine, Finished, Probe, ProgressEvent, Refreshed, SpeedTest};
use super::{client, download, filename, page, probe, refresh, speed};
use crate::bandwidth::Throttle;

impl Engine {
    /// Creates an engine with the default segment count.
    ///
    /// # Errors
    ///
    /// Returns an error when the HTTP client cannot be built.
    pub fn new() -> Result<Self, EngineError> {
        Ok(Self {
            client: client::build_client()?,
            segment_count: DEFAULT_SEGMENTS,
        })
    }

    /// Sets how many parts a large file is split into, clamped to the allowed range.
    #[must_use]
    pub fn with_segment_count(mut self, count: usize) -> Self {
        self.segment_count = count.clamp(MIN_SEGMENTS, MAX_SEGMENTS);
        self
    }

    /// Reads the size, range support, file name and validator of a link.
    ///
    /// # Errors
    ///
    /// Returns an error when the link is invalid or the server cannot be reached.
    pub async fn probe(&self, input: &str) -> Result<Probe, EngineError> {
        probe::probe(&self.client, validate_url(input)?).await
    }

    /// Fetches a web page and lists its `http` and `https` links.
    ///
    /// The page is limited in size and time, and a redirect to another kind of link
    /// is refused.
    ///
    /// # Errors
    ///
    /// Returns an error when the page is too big, too slow or cannot be fetched.
    pub async fn fetch_page_links(&self, input: &str) -> Result<Vec<String>, EngineError> {
        page::fetch_links(&self.client, validate_url(input)?).await
    }

    /// Checks that a new link serves the file of an unfinished download: the same
    /// size, and the same validator when both sides have one.
    ///
    /// The caller stores the link, and the saved segments stay, so the download
    /// continues.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::DifferentFile`] when the link serves another file.
    pub async fn refresh_link(
        &self,
        input: &str,
        stored_total: Option<u64>,
        stored_validator: Option<&str>,
    ) -> Result<Refreshed, EngineError> {
        let url = validate_url(input)?;
        let probe = probe::probe(&self.client, url.clone()).await?;
        let warning = refresh::verify(stored_total, stored_validator, &probe)?;
        Ok(Refreshed { url, warning })
    }

    /// Reads a few seconds of the file, without saving it, to measure the speed.
    ///
    /// # Errors
    ///
    /// Returns an error when the server cannot be reached or answers with a failure.
    pub async fn measure_speed(&self, input: &str) -> Result<SpeedTest, EngineError> {
        speed::measure(&self.client, validate_url(input)?).await
    }

    /// Chooses the final path, never overwriting a file, and the segments.
    ///
    /// This blocks on file system calls and creates the empty `.part` file, which
    /// reserves the name. Call it from `spawn_blocking` in async code.
    ///
    /// # Errors
    ///
    /// Returns an error when the file name is unsafe or the save folder is not usable.
    pub fn prepare(&self, probe: &Probe, save_dir: &Path) -> Result<DownloadPlan, EngineError> {
        filename::ensure_plain_name(&probe.file_name)?;
        std::fs::create_dir_all(save_dir).map_err(error::io_error("create the save folder"))?;
        let final_path = reserve_path(save_dir, &probe.file_name)?;
        Ok(DownloadPlan {
            url: probe.final_url.clone(),
            part_path: part_path(&final_path),
            final_path,
            total_bytes: probe.total_bytes,
            segments: plan_segments(probe.total_bytes, probe.accepts_ranges, self.segment_count),
            validator: probe.validator.clone(),
            checksum: None,
        })
    }

    /// Downloads a plan into its `.part` file, then renames it.
    ///
    /// Segments with saved progress continue from their offsets. If the server cannot
    /// resume, or the file changed, the download restarts from zero and the progress
    /// events carry a notice. On failure or cancel the `.part` file stays.
    ///
    /// # Errors
    ///
    /// Returns an error when the transfer fails, the size does not match or the
    /// download is cancelled.
    pub async fn download(
        &self,
        plan: DownloadPlan,
        events: mpsc::Sender<ProgressEvent>,
        cancel: CancellationToken,
    ) -> Result<Finished, EngineError> {
        self.download_paced(plan, events, cancel, Throttle::unlimited())
            .await
    }

    /// Like [`Engine::download`], but every read passes through `throttle`.
    ///
    /// # Errors
    ///
    /// Same as [`Engine::download`].
    pub async fn download_paced(
        &self,
        plan: DownloadPlan,
        events: mpsc::Sender<ProgressEvent>,
        cancel: CancellationToken,
        throttle: Arc<Throttle>,
    ) -> Result<Finished, EngineError> {
        match self
            .run_plan(&plan, &events, &cancel, None, &throttle)
            .await
        {
            Err(EngineError::FileChanged) if is_resumed(&plan) => {
                let fresh = self.replan(&plan).await?;
                self.run_plan(&fresh, &events, &cancel, Some(CHANGED_NOTICE), &throttle)
                    .await
            }
            other => other,
        }
    }

    /// Runs a plan once, and again as one stream when the server ignores `Range`.
    ///
    /// # Errors
    ///
    /// Returns the error of the transfer, as [`Engine::download`] does.
    async fn run_plan(
        &self,
        plan: &DownloadPlan,
        events: &mpsc::Sender<ProgressEvent>,
        cancel: &CancellationToken,
        notice: Option<&'static str>,
        throttle: &Arc<Throttle>,
    ) -> Result<Finished, EngineError> {
        match download::run(&self.client, plan, events, cancel, notice, throttle).await {
            // Some servers claim range support but answer 200. Start over as one stream.
            Err(EngineError::RangeIgnored) => {
                let notice = notice.or(is_resumed(plan).then_some(NOT_RESUMABLE_NOTICE));
                download::run(
                    &self.client,
                    &plan.as_single_stream(),
                    events,
                    cancel,
                    notice,
                    throttle,
                )
                .await
            }
            other => other,
        }
    }

    /// Probes the link again and plans a fresh download into the same files.
    ///
    /// # Errors
    ///
    /// Returns an error when the probe fails.
    async fn replan(&self, old: &DownloadPlan) -> Result<DownloadPlan, EngineError> {
        let probe = probe::probe(&self.client, old.url.clone()).await?;
        Ok(DownloadPlan {
            url: probe.final_url,
            total_bytes: probe.total_bytes,
            segments: plan_segments(probe.total_bytes, probe.accepts_ranges, self.segment_count),
            validator: probe.validator,
            ..old.clone()
        })
    }
}

/// Returns `true` when the plan already has saved bytes, so it is a resume.
fn is_resumed(plan: &DownloadPlan) -> bool {
    plan.segments.iter().any(|segment| segment.downloaded > 0)
}
