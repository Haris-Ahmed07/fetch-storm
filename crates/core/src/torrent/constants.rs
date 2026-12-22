//! Timings of the torrent engine.

use std::time::Duration;

/// How long a magnet link or `.torrent` URL may take to load its info.
pub const METADATA_TIMEOUT: Duration = Duration::from_secs(60);
/// How often a running job reads the torrent stats.
pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(500);
