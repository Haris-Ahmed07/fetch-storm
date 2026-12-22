//! Data types of the video engine: tools, job input, yt-dlp output and its JSON.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use tokio::runtime::Handle;

use crate::engine::SharedStore;
use crate::model::{CookieBrowser, VideoOptions};

/// Where the helper programs of a video download are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoTools {
    /// Path of the yt-dlp executable.
    pub yt_dlp: PathBuf,
    /// Path of the ffmpeg executable.
    pub ffmpeg: PathBuf,
}

impl VideoTools {
    /// Returns the folder yt-dlp gets as `--ffmpeg-location`.
    #[must_use]
    pub fn ffmpeg_dir(&self) -> &Path {
        self.ffmpeg
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
    }
}

impl VideoTools {
    /// Returns the path of ffprobe, which is shipped in the folder of ffmpeg.
    #[must_use]
    pub fn ffprobe(&self) -> PathBuf {
        let name = format!(
            "{}{}",
            super::constants::FFPROBE,
            std::env::consts::EXE_SUFFIX
        );
        self.ffmpeg_dir().join(name)
    }
}

/// What one video job needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoJobSpec {
    pub url: String,
    /// Folder the file is saved in.
    pub save_dir: PathBuf,
    /// The name shown before the real one is known.
    pub planned_name: String,
    pub options: VideoOptions,
    /// The browser whose saved login yt-dlp reads. Not stored with the row: the
    /// current setting counts when the job starts, so a resume uses it too.
    pub browser: Option<CookieBrowser>,
}

/// The store handle of one running video job.
pub(super) struct VideoJob {
    pub(super) handle: Handle,
    pub(super) store: SharedStore,
    pub(super) id: i64,
}

/// How one run of yt-dlp ended.
pub(super) enum RunEnd {
    /// yt-dlp finished. It holds the file path it printed, if any.
    Done(Option<PathBuf>),
    /// The priority changed a lot. The job starts yt-dlp again with the new limit.
    Restart,
}

/// Everything that goes into one yt-dlp command line.
#[derive(Debug, Clone)]
pub struct VideoArgs<'a> {
    pub url: &'a str,
    /// Folder the file is saved in.
    pub save_dir: &'a Path,
    /// Folder that holds ffmpeg.
    pub ffmpeg_dir: &'a Path,
    pub options: &'a VideoOptions,
    /// The browser whose saved login yt-dlp reads, for private or age-restricted videos.
    pub browser: Option<CookieBrowser>,
    /// Bytes per second. Only read when yt-dlp starts, so the job restarts to change it.
    pub limit_rate: Option<u64>,
}

/// One video quality. The size is an estimate that includes the audio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quality {
    /// Frame height in pixels.
    pub height: u32,
    /// Estimated size in bytes, when yt-dlp reports one.
    pub size: Option<u64>,
}

/// One subtitle language a video offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleLang {
    /// The code yt-dlp takes in `--sub-langs`.
    pub code: String,
    /// The language name, or the code when the site gives none.
    pub name: String,
    /// Made by the video site, not written by people.
    pub auto: bool,
}

impl SubtitleLang {
    /// Returns a value that tells a manual language from an auto one with the same code.
    #[must_use]
    pub fn key(&self) -> String {
        let kind = if self.auto { "auto" } else { "manual" };
        format!("{kind}:{}", self.code)
    }

    /// Returns the text for a menu: the name and code, marked when the captions are automatic.
    #[must_use]
    pub fn label(&self) -> String {
        let auto = if self.auto { " (auto)" } else { "" };
        if self.name == self.code {
            format!("{}{auto}", self.code)
        } else {
            format!("{} [{}]{auto}", self.name, self.code)
        }
    }
}

/// One video of a playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistEntry {
    pub url: String,
    pub title: String,
}

/// What `yt-dlp -J` found behind a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaInfo {
    /// A single video. Qualities are sorted highest first.
    Video {
        title: String,
        qualities: Vec<Quality>,
        /// Written subtitles first, then automatic captions, each sorted by code.
        subtitles: Vec<SubtitleLang>,
        /// Audio language codes of the formats that carry sound, sorted and without repeats.
        audio_langs: Vec<String>,
    },
    /// A playlist or channel, read without its formats.
    Playlist {
        title: String,
        entries: Vec<PlaylistEntry>,
    },
}

/// The fields of the yt-dlp JSON that the parser reads.
#[derive(Deserialize)]
pub(super) struct RawInfo {
    #[serde(rename = "_type")]
    pub(super) kind: Option<String>,
    pub(super) id: Option<String>,
    pub(super) title: Option<String>,
    pub(super) url: Option<String>,
    pub(super) webpage_url: Option<String>,
    pub(super) formats: Option<Vec<RawFormat>>,
    pub(super) entries: Option<Vec<Option<RawInfo>>>,
    pub(super) subtitles: Option<BTreeMap<String, Vec<RawCaption>>>,
    pub(super) automatic_captions: Option<BTreeMap<String, Vec<RawCaption>>>,
}

/// One file of a subtitle language. Only the display name is read.
#[derive(Deserialize)]
pub(super) struct RawCaption {
    pub(super) name: Option<String>,
}

/// yt-dlp writes some numbers as floats, so every number is read as one.
#[derive(Deserialize)]
pub(super) struct RawFormat {
    pub(super) height: Option<f64>,
    pub(super) vcodec: Option<String>,
    pub(super) acodec: Option<String>,
    pub(super) language: Option<String>,
    pub(super) filesize: Option<f64>,
    pub(super) filesize_approx: Option<f64>,
}

/// The kind of a stream in a finished file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StreamKind {
    Audio,
    Subtitle,
}

/// One audio or subtitle stream that ffprobe found in a finished file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ProbedStream {
    pub(super) kind: StreamKind,
    /// The language tag of the stream, lowercase, when it has one.
    pub(super) language: Option<String>,
}

/// The JSON that ffprobe prints.
#[derive(Deserialize)]
pub(super) struct RawProbe {
    pub(super) streams: Option<Vec<RawStream>>,
}

/// One stream of the ffprobe JSON.
#[derive(Deserialize)]
pub(super) struct RawStream {
    pub(super) codec_type: Option<String>,
    pub(super) tags: Option<RawStreamTags>,
}

/// The stream tags the check reads.
#[derive(Deserialize)]
pub(super) struct RawStreamTags {
    pub(super) language: Option<String>,
}
