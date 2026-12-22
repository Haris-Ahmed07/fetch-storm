//! Settings keys, limits and column lists of the store.

pub(super) const DEFAULT_DOWNLOAD_DIR_KEY: &str = "default_download_dir";

pub(super) const MAX_PARALLEL_KEY: &str = "max_parallel";
pub(super) const SPEED_LIMIT_KEY: &str = "speed_limit_bytes";
/// Parallel downloads allowed until the user chooses another value.
pub const DEFAULT_MAX_PARALLEL: usize = 3;
/// Smallest allowed number of parallel downloads.
pub const MIN_MAX_PARALLEL: usize = 1;
/// Largest allowed number of parallel downloads.
pub const MAX_MAX_PARALLEL: usize = 10;

pub(super) const STOP_SHARING_KEY: &str = "stop_sharing_when_done";
pub(super) const FLAG_ON: &str = "1";
pub(super) const FLAG_OFF: &str = "0";
pub(super) const CLIPBOARD_WATCH_KEY: &str = "clipboard_watch";
pub(super) const CLOSE_TO_TRAY_KEY: &str = "close_to_tray";
pub(super) const INSTANCE_ID_KEY: &str = "bridge_instance_id";
/// Holds the SHA-256 hashes of the paired browser tokens, one per line.
pub(super) const PAIRED_TOKENS_KEY: &str = "bridge_paired_tokens";
/// Most browsers that stay paired at once. The oldest pairing goes first.
pub const MAX_PAIRED_BROWSERS: usize = 16;
pub(super) const NOTIFICATIONS_KEY: &str = "notifications";
pub(super) const SCHEDULE_START_ON_KEY: &str = "schedule_start_on";
pub(super) const SCHEDULE_START_KEY: &str = "schedule_start";
pub(super) const SCHEDULE_STOP_ON_KEY: &str = "schedule_stop_on";
pub(super) const SCHEDULE_STOP_KEY: &str = "schedule_stop";
pub(super) const SCHEDULE_DAYS_KEY: &str = "schedule_days";
pub(super) const SCHEDULE_FINISH_KEY: &str = "schedule_on_finish";
pub(super) const UPDATE_CHECK_KEY: &str = "update_check";
pub(super) const UPDATE_CHECKED_AT_KEY: &str = "update_checked_at";
pub(super) const UPDATE_VERSION_KEY: &str = "update_latest_version";
pub(super) const UPDATE_URL_KEY: &str = "update_latest_url";
pub(super) const UPDATE_DISMISSED_KEY: &str = "update_dismissed_version";
pub(super) const COOKIE_BROWSER_KEY: &str = "video_cookie_browser";
pub(super) const SORT_DOWNLOADS_KEY: &str = "sort_downloads";
pub(super) const THEME_KEY: &str = "theme";
pub(super) const REMOTE_ENABLED_KEY: &str = "phone_remote";
pub(super) const REMOTE_PORT_KEY: &str = "phone_remote_port";
/// Default port of the phone remote. The browser bridge skips the saved remote port.
pub const DEFAULT_REMOTE_PORT: u16 = 51736;
/// Smallest allowed remote port. Lower ports need special rights on some systems.
pub const MIN_REMOTE_PORT: u16 = 1024;

/// The columns `read_download` needs.
pub(super) const DOWNLOAD_COLUMNS: &str =
    "id, url, file_name, save_dir, total_bytes, downloaded_bytes, status,
                    priority, engine, created_at, error,
                    video_format, video_max_height, video_audio_kbps,
                    video_sub_tracks, video_sub_embed, video_audio,
                    torrent_hash, torrent_files, checksum, checksum_verified, active_secs";

// Text stored in the `video_format` column.
pub(super) const VIDEO_FORMAT_MP4: &str = "mp4";
pub(super) const VIDEO_FORMAT_MP3: &str = "mp3";

/// Separates the languages in the `video_sub_tracks` column.
pub(super) const SUB_TRACK_SEPARATOR: char = ',';
/// Marks an automatic caption in `video_sub_tracks`. Migration 9 writes the same text.
pub(super) const SUB_AUTO_PREFIX: &str = "auto:";
/// Starts a language in the `video_audio` column.
pub(super) const AUDIO_LANG_PREFIX: &str = "lang:";
/// The `video_audio` text for all audio tracks. Older rows have only this, with no languages.
pub(super) const AUDIO_ALL_TEXT: &str = "all";
/// Starts the language list after `all` in the `video_audio` column, for example `all:en,hi`.
pub(super) const AUDIO_ALL_PREFIX: &str = "all:";
