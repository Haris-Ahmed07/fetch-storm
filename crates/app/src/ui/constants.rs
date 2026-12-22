//! Constants for the application shell.

use std::time::Duration;

/// The video tool whose presence the status bar reports.
pub(super) const YT_DLP: &str = "yt-dlp";
/// Twice a minute, so a scheduled minute is never missed.
pub(super) const SCHEDULER_TICK: Duration = Duration::from_secs(30);
/// Time for the bridge to save a new pairing before the paired count is read again.
pub(super) const PAIR_SAVE_WAIT: Duration = Duration::from_millis(300);
pub(super) const SECONDS_PER_MINUTE: i64 = 60;
pub(super) const CLIPBOARD_POPUP_ADD: &str = "Add";
pub(super) const CLIPBOARD_POPUP_IGNORE: &str = "Ignore";
