//! Constants shared by the `services` submodules.

use std::time::Duration;

pub(super) const DATABASE_FILE: &str = "fetchstorm.db";
/// How long closing the app waits for jobs to stop their child processes.
pub(super) const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(3);
pub(super) const REMOTE_CHANNEL_CAPACITY: usize = 16;
pub(super) const BRIDGE_CHANNEL_CAPACITY: usize = 16;
/// No real .torrent file is this big, so a bigger file is a mistake.
pub(super) const MAX_TORRENT_FILE_BYTES: u64 = 20 * 1024 * 1024;
pub(super) const NO_TORRENT_FILES: &str = "Check at least one file of the torrent.";
pub(super) const TORRENT_ALREADY_ADDED: &str = "This torrent is already in the list.";
pub(super) const REFRESH_NOT_ALLOWED: &str = "Only an unfinished HTTP download can get a new link.";
pub(super) const EXTENSION_FOLDER: &str = "extension";
pub(super) const FIREFOX_PACKAGE: &str = "fetchstorm-firefox.xpi";
