//! Adding video downloads and starting their jobs.

use std::path::Path;
use std::sync::Arc;

use fetchstorm_core::bandwidth::Throttle;
use fetchstorm_core::category::Category;
use fetchstorm_core::engine::{lock_store, EngineError, RunningJob};
use fetchstorm_core::model::{Download, Engine as EngineKind, NewDownload, Priority};
use fetchstorm_core::video::{self, VideoJobSpec};
use tokio_util::sync::CancellationToken;

use super::types::{Services, VideoRequest};
use super::unix_now;

impl Services {
    /// Stores a queued video row. The queue starts it when a slot is free.
    pub async fn add_video(&self, request: &VideoRequest, save_dir: &Path) -> Result<(), String> {
        self.check_folder(save_dir).await?;
        let file_name = video::planned_name(&request.title, &request.options);
        let category = Category::of_new(EngineKind::Video, &file_name, Some(&request.options));
        let dir = self.target_dir(save_dir, category).await?;
        lock_store(&self.store)
            .insert(&NewDownload {
                url: request.url.clone(),
                file_name,
                save_dir: dir,
                total_bytes: request.size,
                priority: Priority::Normal,
                engine: EngineKind::Video,
                video: Some(request.options.clone()),
                torrent: None,
                created_at: unix_now(),
                checksum: None,
            })
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// Starts the video job of a row. A missing tool fails the row with a clear message.
    pub(super) async fn spawn_video(
        &self,
        row: &Download,
        cancel: CancellationToken,
        throttle: Arc<Throttle>,
    ) -> Result<RunningJob, String> {
        let options = row
            .video
            .clone()
            .ok_or_else(|| EngineError::MissingVideoOptions.to_string())?;
        let dirs = self.tool_dirs.clone();
        // A missing tool fails the row with a clear message instead of crashing.
        let tools = self
            .run_blocking(move || video::locate_video_tools(&dirs))
            .await?;
        let spec = VideoJobSpec {
            url: row.url.clone(),
            save_dir: row.save_dir.clone(),
            planned_name: row.file_name.clone(),
            options,
            browser: self.cookie_browser(),
        };
        video::spawn_video_job(
            &self.handle,
            tools,
            Arc::clone(&self.store),
            row.id,
            spec,
            cancel,
            throttle,
        )
        .await
        .map_err(|e| e.to_string())
    }
}
