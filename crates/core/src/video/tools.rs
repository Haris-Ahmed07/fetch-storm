//! Finding the yt-dlp and ffmpeg programs on this computer.

use std::path::PathBuf;

use super::constants::{FFMPEG, YT_DLP};
use super::types::VideoTools;
use crate::engine::EngineError;
use crate::tools::locate_tool;

/// Finds yt-dlp in `extra_dirs` or on `PATH`.
///
/// Blocks on file system calls. Call it from `spawn_blocking` in async code.
///
/// # Errors
///
/// Returns `EngineError::ToolMissing` when yt-dlp is not found.
pub fn locate_yt_dlp(extra_dirs: &[PathBuf]) -> Result<PathBuf, EngineError> {
    locate_tool(YT_DLP, extra_dirs).ok_or(EngineError::ToolMissing(YT_DLP))
}

/// Finds ffmpeg in `extra_dirs` or on `PATH`.
///
/// Blocks on file system calls. Call it from `spawn_blocking` in async code.
///
/// # Errors
///
/// Returns `EngineError::ToolMissing` when ffmpeg is not found.
pub fn locate_ffmpeg(extra_dirs: &[PathBuf]) -> Result<PathBuf, EngineError> {
    locate_tool(FFMPEG, extra_dirs).ok_or(EngineError::ToolMissing(FFMPEG))
}

/// Finds both yt-dlp and ffmpeg.
///
/// Blocks on file system calls. Call it from `spawn_blocking` in async code.
///
/// # Errors
///
/// Returns `EngineError::ToolMissing` for the first tool that is not found.
pub fn locate_video_tools(extra_dirs: &[PathBuf]) -> Result<VideoTools, EngineError> {
    Ok(VideoTools {
        yt_dlp: locate_yt_dlp(extra_dirs)?,
        ffmpeg: locate_ffmpeg(extra_dirs)?,
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn ffmpeg_dir_is_the_folder_of_the_binary() {
        let tools = VideoTools {
            yt_dlp: PathBuf::from("/t/yt-dlp"),
            ffmpeg: PathBuf::from("/t/bin/ffmpeg"),
        };
        assert_eq!(tools.ffmpeg_dir(), Path::new("/t/bin"));
        let bare = VideoTools {
            ffmpeg: PathBuf::from("ffmpeg"),
            ..tools
        };
        assert_eq!(bare.ffmpeg_dir(), Path::new("."));
    }

    #[test]
    fn a_missing_tool_is_reported_by_name() {
        let dir = tempfile::tempdir().expect("temp dir");
        // A tool of this name is not on PATH, so only the error shape is checked.
        let error = locate_tool("fetchstorm-no-such-tool", &[dir.path().to_path_buf()]);
        assert!(error.is_none());
        assert_eq!(
            EngineError::ToolMissing(YT_DLP).to_string(),
            "yt-dlp was not found. Reinstall FetchStorm or put yt-dlp next to the app."
        );
    }
}
