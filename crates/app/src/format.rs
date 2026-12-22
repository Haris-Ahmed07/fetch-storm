//! Formatting of sizes, speeds, times and progress for display.

const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
const STEP: f64 = 1024.0;

/// Human readable size, for example `1.5 GB`.
pub fn format_bytes(bytes: u64) -> String {
    // Precision loss above 2^53 bytes does not matter for display.
    let mut value = bytes as f64;
    let mut unit = 0;
    // Compare the rounded value so 1023.96 KB becomes 1.0 MB, not 1024.0 KB.
    while unit < UNITS.len() - 1 && (value * 10.0).round() / 10.0 >= STEP {
        value /= STEP;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Human readable transfer rate, for example `1.5 MB/s`.
pub fn format_speed(bytes_per_sec: u64) -> String {
    format!("{}/s", format_bytes(bytes_per_sec))
}

/// Short time left, for example `3m 05s`.
pub fn format_eta(secs: u64) -> String {
    let (hours, minutes, seconds) = (secs / 3600, secs % 3600 / 60, secs % 60);
    if hours > 0 {
        format!("{hours}h {minutes:02}m")
    } else if minutes > 0 {
        format!("{minutes}m {seconds:02}s")
    } else {
        format!("{seconds}s")
    }
}

/// The running time of a finished download, for example `Took 4m 12s`. A zero means the time
/// was never kept, as on rows from before it was, so there is no text.
pub fn took_text(active_secs: u64) -> Option<String> {
    (active_secs > 0).then(|| format!("Took {}", format_eta(active_secs)))
}

/// The average speed of a finished download, for example `avg 22.9 MB/s`. No text without a time.
pub fn average_text(bytes: u64, active_secs: u64) -> Option<String> {
    (active_secs > 0).then(|| format!("avg {}", format_speed(bytes / active_secs)))
}

/// The transferred amount next to the total, for example `2.8 GB / 5.7 GB`.
/// With an unknown total it is only the transferred amount.
pub fn format_transfer(downloaded: u64, total: Option<u64>) -> String {
    match total.filter(|&t| t > 0) {
        Some(total) => format!("{} / {}", format_bytes(downloaded), format_bytes(total)),
        None => format_bytes(downloaded),
    }
}

/// Whole percent done, or `None` when the total size is unknown.
pub fn progress_percent(downloaded: u64, total: Option<u64>) -> Option<u8> {
    let total = total.filter(|&t| t > 0)?;
    let percent = (u128::from(downloaded) * 100 / u128::from(total)).min(100);
    u8::try_from(percent).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1_048_575), "1.0 MB");
        assert_eq!(format_bytes(3 * 1024 * 1024 * 1024), "3.0 GB");
    }

    #[test]
    fn formats_speed_and_eta() {
        assert_eq!(format_speed(1536), "1.5 KB/s");
        assert_eq!(format_eta(7), "7s");
        assert_eq!(format_eta(185), "3m 05s");
        assert_eq!(format_eta(3725), "1h 02m");
    }

    #[test]
    fn the_took_text_covers_seconds_minutes_and_hours() {
        // A zero is an unknown time, so it has no text.
        assert_eq!(took_text(0), None);
        assert_eq!(took_text(1).as_deref(), Some("Took 1s"));
        assert_eq!(took_text(252).as_deref(), Some("Took 4m 12s"));
        assert_eq!(took_text(3600).as_deref(), Some("Took 1h 00m"));
        assert_eq!(took_text(3725).as_deref(), Some("Took 1h 02m"));
    }

    #[test]
    fn the_average_speed_needs_a_time() {
        assert_eq!(average_text(500, 0), None);
        assert_eq!(average_text(0, 5).as_deref(), Some("avg 0 B/s"));
        assert_eq!(
            average_text(6 * 1024 * 1024 * 1024, 252).as_deref(),
            Some("avg 24.4 MB/s")
        );
    }

    #[test]
    fn formats_the_transfer_with_and_without_a_total() {
        let gib = 1024 * 1024 * 1024;
        assert_eq!(
            format_transfer(3 * gib / 2, Some(3 * gib)),
            "1.5 GB / 3.0 GB"
        );
        assert_eq!(format_transfer(1536, None), "1.5 KB");
        assert_eq!(format_transfer(1536, Some(0)), "1.5 KB");
        assert_eq!(format_transfer(0, Some(2048)), "0 B / 2.0 KB");
        assert_eq!(format_transfer(2048, Some(2048)), "2.0 KB / 2.0 KB");
    }

    #[test]
    fn computes_percent() {
        assert_eq!(progress_percent(50, Some(200)), Some(25));
        assert_eq!(progress_percent(500, Some(200)), Some(100));
        assert_eq!(progress_percent(5, None), None);
        assert_eq!(progress_percent(5, Some(0)), None);
    }
}
