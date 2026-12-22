//! Reading the progress lines that yt-dlp prints.

use super::constants::PROGRESS_PREFIX;
use crate::engine::ProgressEvent;

/// Reads one progress line made by the template in `build_args`.
/// Returns `None` for any other line.
#[must_use]
pub fn parse_progress(line: &str) -> Option<ProgressEvent> {
    let mut parts = line
        .trim()
        .strip_prefix(PROGRESS_PREFIX)?
        .split_whitespace();
    let downloaded = number(parts.next()?)?;
    let total = number(parts.next()?);
    let estimate = number(parts.next()?);
    let speed = number(parts.next()?);
    let eta = number(parts.next()?);
    Some(ProgressEvent {
        downloaded_bytes: downloaded,
        // The exact total is missing for some streams, and the estimate is then the best guess.
        total_bytes: total.or(estimate),
        speed_bytes_per_sec: speed.unwrap_or(0),
        eta_secs: eta,
        segments: Vec::new(),
        validator: None,
        notice: None,
        peers: None,
    })
}

/// Parses a number yt-dlp printed. It prints `NA` for an unknown value and may print whole numbers as floats.
fn number(text: &str) -> Option<u64> {
    let value: f64 = text.parse().ok()?;
    (value.is_finite() && value >= 0.0).then_some(value as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_line_is_read() {
        let event = parse_progress("SGPROG 500 1000 NA 250.5 2").expect("event");
        assert_eq!(event.downloaded_bytes, 500);
        assert_eq!(event.total_bytes, Some(1000));
        assert_eq!(event.speed_bytes_per_sec, 250);
        assert_eq!(event.eta_secs, Some(2));
        assert!(event.segments.is_empty());
    }

    #[test]
    fn the_estimate_stands_in_for_a_missing_total() {
        let event = parse_progress("SGPROG 10 NA 2000.7 NA NA").expect("event");
        assert_eq!(event.total_bytes, Some(2000));
        assert_eq!(event.speed_bytes_per_sec, 0);
        assert_eq!(event.eta_secs, None);
    }

    #[test]
    fn other_lines_are_not_progress() {
        for line in [
            "",
            "/home/a/Video [abc].mp4",
            "[download] 50% of 10MiB",
            "SGPROG",
            "SGPROG NA 100 NA 5 5",
            "SGPROG 1 2 3",
        ] {
            assert_eq!(parse_progress(line), None, "{line}");
        }
    }
}
