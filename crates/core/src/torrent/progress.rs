//! Reading the state of a running torrent: failures and progress events.

use librqbit::{TorrentStats, TorrentStatsState};

use crate::engine::ProgressEvent;

/// Returns the error text of a torrent that cannot go on.
pub(super) fn failure(stats: &TorrentStats) -> Option<String> {
    matches!(stats.state, TorrentStatsState::Error).then(|| {
        stats
            .error
            .clone()
            .unwrap_or_else(|| "the torrent stopped".to_owned())
    })
}

/// Builds a progress event from the session stats, capped at `total`.
pub(super) fn progress_event(stats: &TorrentStats, total: u64) -> ProgressEvent {
    let live = stats.live.as_ref();
    let speed = live.map_or(0, |live| live.download_speed.as_bytes());
    let downloaded = stats.progress_bytes.min(total);
    // librqbit does not expose its own estimate, so divide the bytes left by the speed.
    let eta_secs = (speed > 0).then(|| (total - downloaded).div_ceil(speed));
    ProgressEvent {
        downloaded_bytes: downloaded,
        total_bytes: Some(total),
        speed_bytes_per_sec: speed,
        eta_secs,
        segments: Vec::new(),
        validator: None,
        notice: None,
        peers: live.map(|live| live.snapshot.peer_stats.live),
    }
}
