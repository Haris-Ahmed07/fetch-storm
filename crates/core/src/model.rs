//! Plain data types shared by the store, the engines and the app.

use std::path::PathBuf;

use crate::checksum::Checksum;

mod video_options;

pub use video_options::{
    is_language_code, output_container, AudioChoice, Container, SubtitleChoice, SubtitleTrack,
    VideoOptions,
};

/// Lifecycle state of a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    /// Waiting for a free download slot.
    Queued,
    /// A job is running.
    Downloading,
    /// Stopped by the user or by the queue.
    Paused,
    /// The file is complete.
    Completed,
    /// Stopped by an error, kept in `Download::error`.
    Failed,
}

impl Status {
    /// Every status, in lifecycle order.
    pub const ALL: [Status; 5] = [
        Status::Queued,
        Status::Downloading,
        Status::Paused,
        Status::Completed,
        Status::Failed,
    ];

    /// Returns the stored text form, which [`Status::parse`] reads back.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Queued => "queued",
            Status::Downloading => "downloading",
            Status::Paused => "paused",
            Status::Completed => "completed",
            Status::Failed => "failed",
        }
    }

    /// Parses the stored text form. Returns `None` for an unknown value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == value)
    }
}

/// Status line text of a download that the queue paused for a higher priority one.
///
/// It is stored in the `error` column of the paused row, because only failed rows
/// otherwise use that column.
pub const QUEUE_PAUSE_NOTE: &str = "Waiting, higher priority running";

/// Queue priority of a download.
///
/// Variants are declared highest first, so the derived `Ord` sorts `High` first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Priority {
    /// Runs before all other downloads.
    High,
    /// The default.
    Normal,
    /// Runs after all other downloads.
    Low,
}

impl Priority {
    const ALL: [Priority; 3] = [Priority::High, Priority::Normal, Priority::Low];

    /// Returns the stored text form, which [`Priority::parse`] reads back.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Priority::High => "high",
            Priority::Normal => "normal",
            Priority::Low => "low",
        }
    }

    /// Parses the stored text form. Returns `None` for an unknown value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == value)
    }

    /// Returns the numeric rank stored in SQLite, so `ORDER BY` matches the `Ord` impl.
    #[must_use]
    pub fn rank(self) -> i64 {
        self as i64
    }
}

/// Which engine downloads the item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Engine {
    /// Plain HTTP or HTTPS file download.
    Http,
    /// `BitTorrent` download.
    Torrent,
    /// Video or audio download through yt-dlp.
    Video,
}

impl Engine {
    const ALL: [Engine; 3] = [Engine::Http, Engine::Torrent, Engine::Video];

    /// Returns the stored text form, which [`Engine::parse`] reads back.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Engine::Http => "http",
            Engine::Torrent => "torrent",
            Engine::Video => "video",
        }
    }

    /// Parses the stored text form. Returns `None` for an unknown value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.as_str() == value)
    }
}

/// A browser whose saved login yt-dlp can use. The list is fixed, so only these
/// names ever reach the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CookieBrowser {
    /// Google Chrome.
    Chrome,
    /// Chromium.
    Chromium,
    /// Mozilla Firefox.
    Firefox,
    /// Microsoft Edge.
    Edge,
    /// Brave.
    Brave,
    /// Opera.
    Opera,
    /// Vivaldi.
    Vivaldi,
}

impl CookieBrowser {
    /// Every supported browser.
    pub const ALL: [CookieBrowser; 7] = [
        CookieBrowser::Chrome,
        CookieBrowser::Chromium,
        CookieBrowser::Firefox,
        CookieBrowser::Edge,
        CookieBrowser::Brave,
        CookieBrowser::Opera,
        CookieBrowser::Vivaldi,
    ];

    /// Returns the name `--cookies-from-browser` expects. It is also the stored value.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            CookieBrowser::Chrome => "chrome",
            CookieBrowser::Chromium => "chromium",
            CookieBrowser::Firefox => "firefox",
            CookieBrowser::Edge => "edge",
            CookieBrowser::Brave => "brave",
            CookieBrowser::Opera => "opera",
            CookieBrowser::Vivaldi => "vivaldi",
        }
    }

    /// Returns the display name shown in the settings.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            CookieBrowser::Chrome => "Chrome",
            CookieBrowser::Chromium => "Chromium",
            CookieBrowser::Firefox => "Firefox",
            CookieBrowser::Edge => "Edge",
            CookieBrowser::Brave => "Brave",
            CookieBrowser::Opera => "Opera",
            CookieBrowser::Vivaldi => "Vivaldi",
        }
    }

    /// Parses the stored name. Returns `None` for an unknown value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.as_str() == value)
    }
}

/// The colour theme of the app window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    /// Dark colours. The default.
    #[default]
    Dark,
    /// Light colours.
    Light,
    /// Follows the colour scheme of the operating system.
    System,
}

impl Theme {
    /// Every theme, in the order the settings list them.
    pub const ALL: [Theme; 3] = [Theme::Dark, Theme::Light, Theme::System];

    /// Returns the stored value. It is also the value of the `data-theme` attribute.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Theme::Dark => "dark",
            Theme::Light => "light",
            Theme::System => "system",
        }
    }

    /// Returns the display name shown in the settings.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Theme::Dark => "Dark",
            Theme::Light => "Light",
            Theme::System => "System",
        }
    }

    /// Parses the stored value. Returns `None` for an unknown value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.as_str() == value)
    }
}

/// A finished download and the time it finished.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryEntry {
    /// The finished download.
    pub download: Download,
    /// Unix time in seconds.
    pub finished_at: i64,
}

/// What a torrent row keeps in the list.
///
/// The `.torrent` bytes are not here, because the list is read often.
/// `Store::torrent_bytes` reads them for the job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentRef {
    /// Lower case hex.
    pub info_hash: String,
    /// Indexes of the files the user wants, in torrent order.
    pub files: Vec<usize>,
}

/// A torrent that is not stored yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTorrent {
    /// Lower case hex.
    pub info_hash: String,
    /// Indexes of the files the user wants, in torrent order.
    pub files: Vec<usize>,
    /// The whole `.torrent` file. A magnet link has it after its info is loaded.
    pub bytes: Vec<u8>,
}

/// A stored download.
#[derive(Debug, Clone, PartialEq)]
pub struct Download {
    /// Row id assigned by the store.
    pub id: i64,
    /// Source link.
    pub url: String,
    /// Name of the file inside `save_dir`.
    pub file_name: String,
    /// Folder that holds the file.
    pub save_dir: PathBuf,
    /// Size in bytes, `None` while unknown.
    pub total_bytes: Option<u64>,
    /// Bytes saved so far.
    pub downloaded_bytes: u64,
    /// Lifecycle state.
    pub status: Status,
    /// Queue priority.
    pub priority: Priority,
    /// Engine that runs the download.
    pub engine: Engine,
    /// Set for `Engine::Video` rows only.
    pub video: Option<VideoOptions>,
    /// Set for `Engine::Torrent` rows only.
    pub torrent: Option<TorrentRef>,
    /// Unix time in seconds.
    pub created_at: i64,
    /// Failure reason, or the queue pause note of a paused row.
    pub error: Option<String>,
    /// The hash the user wants the finished file to have.
    pub checksum: Option<Checksum>,
    /// The finished file matched `checksum`.
    pub checksum_verified: bool,
    /// Seconds the download was really running. Paused and queued time is not counted.
    /// It is 0 for rows from before the time was kept.
    pub active_secs: u64,
}

/// A download that is not stored yet. The store assigns the id.
#[derive(Debug, Clone, PartialEq)]
pub struct NewDownload {
    /// Source link.
    pub url: String,
    /// Name of the file inside `save_dir`.
    pub file_name: String,
    /// Folder that holds the file.
    pub save_dir: PathBuf,
    /// Size in bytes, `None` while unknown.
    pub total_bytes: Option<u64>,
    /// Queue priority.
    pub priority: Priority,
    /// Engine that runs the download.
    pub engine: Engine,
    /// Set for `Engine::Video` rows only.
    pub video: Option<VideoOptions>,
    /// Set for `Engine::Torrent` rows only.
    pub torrent: Option<NewTorrent>,
    /// Unix time in seconds.
    pub created_at: i64,
    /// Only HTTP downloads are checked.
    pub checksum: Option<Checksum>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_priority_sorts_first() {
        let mut items = [Priority::Low, Priority::High, Priority::Normal];
        items.sort();
        assert_eq!(items, [Priority::High, Priority::Normal, Priority::Low]);
    }

    #[test]
    fn rank_follows_ordering() {
        assert!(Priority::High.rank() < Priority::Normal.rank());
        assert!(Priority::Normal.rank() < Priority::Low.rank());
    }

    #[test]
    fn enums_round_trip_through_text() {
        for status in Status::ALL {
            assert_eq!(Status::parse(status.as_str()), Some(status));
        }
        for priority in Priority::ALL {
            assert_eq!(Priority::parse(priority.as_str()), Some(priority));
        }
        for engine in Engine::ALL {
            assert_eq!(Engine::parse(engine.as_str()), Some(engine));
        }
        assert_eq!(Status::parse("nope"), None);
        for browser in CookieBrowser::ALL {
            assert_eq!(CookieBrowser::parse(browser.as_str()), Some(browser));
        }
        assert_eq!(CookieBrowser::parse("Chrome; rm"), None);
        for theme in Theme::ALL {
            assert_eq!(Theme::parse(theme.as_str()), Some(theme));
        }
        assert_eq!(Theme::parse("blue"), None);
        assert_eq!(Theme::default(), Theme::Dark);
    }
}
