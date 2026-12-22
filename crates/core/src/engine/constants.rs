//! Limits, timeouts and fixed texts of the download engine.

use std::time::Duration;

/// Number of segments a large file is split into unless configured otherwise.
pub const DEFAULT_SEGMENTS: usize = 8;
/// Lowest accepted segment count: a single stream.
pub const MIN_SEGMENTS: usize = 1;
/// Highest accepted segment count.
pub const MAX_SEGMENTS: usize = 16;
/// Files smaller than this many bytes download as one stream.
pub const MIN_SPLIT_BYTES: u64 = 1024 * 1024;

/// Shown when the file changed on the server and the download restarted.
pub(super) const CHANGED_NOTICE: &str =
    "The file changed on the server, so the download restarted from zero.";
/// Shown when the server cannot resume and the download restarted.
pub(super) const NOT_RESUMABLE_NOTICE: &str =
    "The server does not support resuming, so the download restarted from zero.";
/// Warning shown when the new link was accepted on its size alone.
pub const NO_VALIDATOR_WARNING: &str =
    "The server sends no ETag or Last-Modified, so only the size could be checked.";

// HTTP client.
pub(super) const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Max silence between two chunks. A slow but steady download never hits it.
pub(super) const READ_TIMEOUT: Duration = Duration::from_secs(30);
pub(super) const MAX_REDIRECTS: usize = 10;

// Add from page.
/// Largest page body read, in bytes. A bigger page is not a page of links, and reading it would waste memory.
pub const MAX_PAGE_BYTES: usize = 5 * 1024 * 1024;
/// Time limit for the whole page fetch. The client only limits connecting and silence between chunks.
pub const PAGE_TIMEOUT: Duration = Duration::from_secs(30);
/// Attributes that can hold a link to a file.
pub(super) const LINK_ATTRIBUTES: [&str; 2] = ["href", "src"];

// Speed test.
/// Stop after this long, so a check of many links stays quick.
pub(super) const SPEED_TEST_MAX_DURATION: Duration = Duration::from_secs(2);
/// Stop after this many bytes.
pub(super) const SPEED_TEST_MAX_BYTES: u64 = 2 * 1024 * 1024;

// Segment workers.
/// Failed attempts without progress before a segment gives up.
pub(super) const MAX_RETRIES: u32 = 3;
/// Delay before the first retry. It doubles with each further retry.
pub(super) const RETRY_BASE_DELAY: Duration = Duration::from_millis(500);
/// A server that limits connections answers 429 to the segments that come too many.
/// They keep waiting, since a finished segment frees a place, so this budget is bigger.
pub(super) const MAX_THROTTLED_WAITS: u32 = 12;
pub(super) const THROTTLED_BASE_DELAY: Duration = Duration::from_millis(250);
pub(super) const THROTTLED_MAX_DELAY: Duration = Duration::from_secs(8);

// Progress reporting.
/// How often the reporter wakes up: about 4 events per second.
pub(super) const REPORT_INTERVAL: Duration = Duration::from_millis(250);
/// Span of the moving average used for the speed.
pub(super) const SPEED_WINDOW: Duration = Duration::from_secs(3);

// Background jobs. The store interval and the event queue size live in `crate::constants`.
/// The status text of a row whose finished file did not match its checksum.
pub(super) const CHECKSUM_MISMATCH_TEXT: &str = "Checksum mismatch";

// File names.
/// Used when neither the server nor the URL gives a usable name.
pub(super) const FALLBACK_NAME: &str = "download";
/// Leaves room for " (99)" and ".part" under the usual 255 byte limit.
pub(super) const MAX_NAME_BYTES: usize = 200;
/// Longer extensions are treated as part of the stem when a name is shortened.
pub(super) const MAX_EXTENSION_BYTES: usize = 20;
/// Number of numbered names tried before giving up.
pub(super) const MAX_UNIQUE_TRIES: u32 = 10_000;
/// Suffix of the temporary file a download is written to.
pub(super) const PART_SUFFIX: &str = ".part";
/// Characters that are invalid in file names on Windows.
pub(super) const FORBIDDEN_CHARS: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
/// Names Windows reserves for devices, whatever the extension.
pub(super) const RESERVED_STEMS: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];
