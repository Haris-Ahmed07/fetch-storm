//! Pure text and state rules for a download row.

use fetchstorm_core::model::{Download, Engine, Priority, Status, QUEUE_PAUSE_NOTE};

use super::constants::{CHECKSUM_OK_TEXT, NOT_AVAILABLE};
use crate::format::{format_bytes, format_eta, format_speed, format_transfer};
use crate::ui::sidebar::status_label;

/// The CSS modifier of a status.
pub(super) fn status_class(status: Status) -> &'static str {
    match status {
        Status::Downloading => "st-downloading",
        Status::Queued => "st-queued",
        Status::Paused => "st-paused",
        Status::Completed => "st-completed",
        Status::Failed => "st-failed",
    }
}

/// The CSS modifier of the status text. A completed row with a notice shows it as a warning.
pub(super) fn status_text_class(download: &Download) -> &'static str {
    if download.status == Status::Completed && download.error.is_some() {
        "st-notice"
    } else {
        status_class(download.status)
    }
}

/// The label of a download engine.
pub(crate) fn engine_label(engine: Engine) -> &'static str {
    match engine {
        Engine::Http => "HTTP",
        Engine::Torrent => "Torrent",
        Engine::Video => "Video",
    }
}

/// The label of a priority.
pub(super) fn priority_label(priority: Priority) -> &'static str {
    match priority {
        Priority::High => "High",
        Priority::Normal => "Normal",
        Priority::Low => "Low",
    }
}

/// `parts` is the live segment count and `peers` the live peer count. Both are
/// known only while the download runs, and a download has one of them.
pub(super) fn status_line(download: &Download, parts: Option<usize>, peers: Option<u32>) -> String {
    match (download.status, &download.error, parts, peers) {
        (Status::Failed, Some(error), _, _) => format!("Failed: {error}"),
        // Only the queue's own note is shown. Any other text on a paused row is stale.
        (Status::Paused, Some(note), _, _) if note == QUEUE_PAUSE_NOTE => note.clone(),
        // A finished video can carry a notice, such as a subtitle language that was not found.
        (Status::Completed, Some(notice), _, _) => format!("Completed. {notice}"),
        (Status::Completed, _, _, _) if download.checksum_verified => CHECKSUM_OK_TEXT.to_owned(),
        (Status::Downloading, _, Some(1), _) => "Downloading, 1 part".to_owned(),
        (Status::Downloading, _, Some(count), _) => format!("Downloading, {count} parts"),
        (Status::Downloading, _, _, Some(1)) => "Downloading, 1 peer".to_owned(),
        (Status::Downloading, _, _, Some(count)) => format!("Downloading, {count} peers"),
        (status, _, _, _) => status_label(status).to_owned(),
    }
}

/// The size shown in the meta line. A finished row shows its total. An unfinished
/// row shows how much it has next to the total, when the total is known.
pub(super) fn size_text(status: Status, downloaded: u64, total: Option<u64>) -> String {
    if status == Status::Completed {
        return total.map_or_else(|| NOT_AVAILABLE.to_owned(), format_bytes);
    }
    if total.is_none() && downloaded == 0 {
        return NOT_AVAILABLE.to_owned();
    }
    format_transfer(downloaded, total)
}

/// What the right-hand column of a row shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct RowStats {
    /// Whole percent done. `None` for a finished row or an unknown total.
    pub percent: Option<u8>,
    /// Empty unless the job runs.
    pub speed: String,
    /// Time left. Empty unless the job runs and knows it.
    pub eta: String,
}

/// The right-hand column: percent, and speed with time left while the job runs.
pub(super) fn row_stats(
    status: Status,
    live: Option<(u64, Option<u64>)>,
    percent: Option<u8>,
) -> RowStats {
    let percent = percent.filter(|_| status != Status::Completed);
    match live {
        Some((speed, eta)) => RowStats {
            percent,
            speed: format_speed(speed),
            eta: eta.map_or_else(String::new, |secs| format!("{} left", format_eta(secs))),
        },
        None => RowStats {
            percent,
            ..RowStats::default()
        },
    }
}

/// A finished download has no use for a bar. A paused or failed one shows how far it got.
pub(super) fn shows_bar(status: Status) -> bool {
    status != Status::Completed
}

/// Whether the row has a job that a pause stops.
pub(super) fn can_pause(status: Status) -> bool {
    matches!(status, Status::Downloading | Status::Queued)
}

/// A new link only makes sense for an HTTP download that still has bytes to get.
pub(super) fn can_refresh_link(download: &Download) -> bool {
    download.engine == Engine::Http && download.status != Status::Completed
}

/// A torrent is a folder of files or a single one, so only the other kinds have one file to hash.
pub(super) fn can_copy_sha256(download: &Download) -> bool {
    download.status == Status::Completed && download.engine != Engine::Torrent
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::test_support::sample_download;

    #[test]
    fn failed_status_line_includes_the_error() {
        let mut download = sample_download(Status::Failed);
        download.error = Some("connection reset".to_owned());
        assert_eq!(
            status_line(&download, None, None),
            "Failed: connection reset"
        );
    }

    #[test]
    fn a_completed_status_line_shows_its_notice() {
        let mut download = sample_download(Status::Completed);
        download.error = Some("Not on the site: ur subtitles".to_owned());
        assert_eq!(
            status_line(&download, None, None),
            "Completed. Not on the site: ur subtitles"
        );
    }

    #[test]
    fn a_completed_row_with_a_notice_uses_the_warning_class() {
        let mut download = sample_download(Status::Completed);
        assert_eq!(status_text_class(&download), "st-completed");
        download.error = Some("Not on the site: Urdu subtitles".to_owned());
        assert_eq!(status_text_class(&download), "st-notice");
    }

    #[test]
    fn other_status_lines_use_the_label() {
        assert_eq!(
            status_line(&sample_download(Status::Paused), None, None),
            "Paused"
        );
        // A stale error text must not leak into a non-failed status.
        let mut download = sample_download(Status::Queued);
        download.error = Some("old".to_owned());
        assert_eq!(status_line(&download, None, None), "Queued");
    }

    #[test]
    fn a_row_paused_by_the_queue_says_why() {
        let mut download = sample_download(Status::Paused);
        download.error = Some(QUEUE_PAUSE_NOTE.to_owned());
        assert_eq!(
            status_line(&download, None, None),
            "Waiting, higher priority running"
        );
        download.error = Some("something else".to_owned());
        assert_eq!(status_line(&download, None, None), "Paused");
    }

    #[test]
    fn a_verified_checksum_shows_on_the_completed_row_only() {
        let mut download = sample_download(Status::Completed);
        assert_eq!(status_line(&download, None, None), "Completed");
        download.checksum_verified = true;
        assert_eq!(status_line(&download, None, None), "Checksum OK");
    }

    #[test]
    fn a_checksum_mismatch_shows_as_a_failed_row() {
        let mut download = sample_download(Status::Failed);
        download.error = Some("Checksum mismatch".to_owned());
        assert_eq!(
            status_line(&download, None, None),
            "Failed: Checksum mismatch"
        );
    }

    #[test]
    fn refresh_link_is_for_unfinished_http_rows() {
        for status in Status::ALL {
            let download = sample_download(status);
            assert_eq!(can_refresh_link(&download), status != Status::Completed);
        }
        let mut video = sample_download(Status::Paused);
        video.engine = Engine::Video;
        assert!(!can_refresh_link(&video));
    }

    #[test]
    fn copy_sha256_is_for_completed_files() {
        assert!(can_copy_sha256(&sample_download(Status::Completed)));
        assert!(!can_copy_sha256(&sample_download(Status::Paused)));
        let mut video = sample_download(Status::Completed);
        video.engine = Engine::Video;
        assert!(can_copy_sha256(&video));
        video.engine = Engine::Torrent;
        assert!(!can_copy_sha256(&video));
    }

    #[test]
    fn running_status_line_shows_the_part_count() {
        let download = sample_download(Status::Downloading);
        assert_eq!(
            status_line(&download, Some(8), None),
            "Downloading, 8 parts"
        );
        assert_eq!(status_line(&download, Some(1), None), "Downloading, 1 part");
        assert_eq!(status_line(&download, None, None), "Downloading");
    }

    #[test]
    fn a_running_torrent_shows_its_peer_count() {
        let download = sample_download(Status::Downloading);
        assert_eq!(
            status_line(&download, None, Some(12)),
            "Downloading, 12 peers"
        );
        assert_eq!(status_line(&download, None, Some(1)), "Downloading, 1 peer");
        assert_eq!(
            status_line(&download, None, Some(0)),
            "Downloading, 0 peers"
        );
        // A peer count means nothing once the download has stopped.
        let paused = sample_download(Status::Paused);
        assert_eq!(status_line(&paused, None, Some(12)), "Paused");
    }

    #[test]
    fn a_running_row_shows_percent_speed_and_time_left() {
        let stats = row_stats(Status::Downloading, Some((2048, Some(65))), Some(10));
        assert_eq!(stats.percent, Some(10));
        assert_eq!(stats.speed, "2.0 KB/s");
        assert_eq!(stats.eta, "1m 05s left");
        let unknown = row_stats(Status::Downloading, Some((2048, None)), None);
        assert_eq!(unknown.percent, None);
        assert_eq!(unknown.eta, "");
    }

    #[test]
    fn an_idle_row_shows_its_saved_percent_unless_it_is_done() {
        let paused = row_stats(Status::Paused, None, Some(33));
        assert_eq!(paused.percent, Some(33));
        assert!(paused.speed.is_empty() && paused.eta.is_empty());
        assert_eq!(
            row_stats(Status::Completed, None, Some(100)),
            RowStats::default()
        );
        assert_eq!(row_stats(Status::Queued, None, None), RowStats::default());
    }

    #[test]
    fn the_size_shows_progress_until_the_row_is_done() {
        let gib = 1024 * 1024 * 1024;
        assert_eq!(
            size_text(Status::Downloading, gib, Some(2 * gib)),
            "1.0 GB / 2.0 GB"
        );
        assert_eq!(size_text(Status::Paused, 2048, None), "2.0 KB");
        assert_eq!(size_text(Status::Queued, 0, Some(2048)), "0 B / 2.0 KB");
        assert_eq!(size_text(Status::Queued, 0, None), NOT_AVAILABLE);
        assert_eq!(size_text(Status::Completed, 2048, Some(2048)), "2.0 KB");
    }

    #[test]
    fn only_unfinished_rows_show_a_bar() {
        assert!(shows_bar(Status::Failed));
        assert!(shows_bar(Status::Downloading));
        assert!(!shows_bar(Status::Completed));
    }
}
