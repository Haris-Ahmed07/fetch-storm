//! The settings fields as typed, and the checks that turn them into saved values.

use std::path::PathBuf;

use fetchstorm_core::model::{CookieBrowser, Theme};
use fetchstorm_core::store::{MAX_MAX_PARALLEL, MIN_MAX_PARALLEL, MIN_REMOTE_PORT};

use super::constants::{KIB, MIB, NO_FOLDER_TEXT, SPEED_LIMIT_ERROR};
use super::types::{SettingsValues, SpeedUnit};

/// The number and unit to show for a saved limit. A whole number of MB/s shows as MB/s.
pub(super) fn split_speed_limit(limit: Option<u64>) -> (String, SpeedUnit) {
    match limit {
        None => ("0".to_owned(), SpeedUnit::Kb),
        Some(bytes) if bytes % MIB == 0 => ((bytes / MIB).to_string(), SpeedUnit::Mb),
        Some(bytes) => (bytes.div_ceil(KIB).to_string(), SpeedUnit::Kb),
    }
}

/// The limit in bytes per second that the text and unit mean. 0 means no limit.
pub(super) fn parse_speed_limit(text: &str, unit: SpeedUnit) -> Option<Option<u64>> {
    let number = text.trim().parse::<u64>().ok()?;
    if number == 0 {
        return Some(None);
    }
    number.checked_mul(unit.bytes()).map(Some)
}

/// The port text as a port the phone remote may use.
pub(super) fn parse_remote_port(text: &str) -> Option<u16> {
    text.trim()
        .parse::<u16>()
        .ok()
        .filter(|port| *port >= MIN_REMOTE_PORT)
}

/// What the fields show right now, as typed. Text stays text until Save checks it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Draft {
    pub(super) dir: Option<PathBuf>,
    pub(super) limit_text: String,
    pub(super) speed_text: String,
    pub(super) speed_unit: SpeedUnit,
    pub(super) stop_sharing: bool,
    pub(super) clipboard_watch: bool,
    pub(super) close_to_tray: bool,
    pub(super) notifications: bool,
    pub(super) update_check: bool,
    pub(super) video_browser: Option<CookieBrowser>,
    pub(super) sort_downloads: bool,
    pub(super) theme: Theme,
    pub(super) remote_enabled: bool,
    pub(super) remote_port_text: String,
}

impl Draft {
    /// The values to save, or the message that tells the user what to fix.
    pub(super) fn to_values(&self) -> Result<SettingsValues, String> {
        let dir = self.dir.clone().ok_or_else(|| NO_FOLDER_TEXT.to_owned())?;
        let speed_limit = parse_speed_limit(&self.speed_text, self.speed_unit)
            .ok_or_else(|| SPEED_LIMIT_ERROR.to_owned())?;
        let remote_port = parse_remote_port(&self.remote_port_text).ok_or_else(|| {
            format!("The phone remote port must be a number from {MIN_REMOTE_PORT} to 65535.")
        })?;
        let limit = self
            .limit_text
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|limit| (MIN_MAX_PARALLEL..=MAX_MAX_PARALLEL).contains(limit))
            .ok_or_else(|| {
                format!(
                    "Run at once must be a number from {MIN_MAX_PARALLEL} to {MAX_MAX_PARALLEL}."
                )
            })?;
        Ok(SettingsValues {
            dir,
            limit,
            speed_limit,
            stop_sharing: self.stop_sharing,
            clipboard_watch: self.clipboard_watch,
            close_to_tray: self.close_to_tray,
            notifications: self.notifications,
            update_check: self.update_check,
            video_browser: self.video_browser,
            sort_downloads: self.sort_downloads,
            theme: self.theme,
            remote_enabled: self.remote_enabled,
            remote_port,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speed_limit_text_becomes_bytes_per_second() {
        assert_eq!(parse_speed_limit("0", SpeedUnit::Mb), Some(None));
        assert_eq!(
            parse_speed_limit(" 512 ", SpeedUnit::Kb),
            Some(Some(512 * KIB))
        );
        assert_eq!(parse_speed_limit("2", SpeedUnit::Mb), Some(Some(2 * MIB)));
        assert_eq!(parse_speed_limit("", SpeedUnit::Kb), None);
        assert_eq!(parse_speed_limit("1.5", SpeedUnit::Mb), None);
        assert_eq!(parse_speed_limit("-3", SpeedUnit::Kb), None);
        // A number too big for bytes is refused, not wrapped.
        assert_eq!(
            parse_speed_limit(&u64::MAX.to_string(), SpeedUnit::Mb),
            None
        );
    }

    #[test]
    fn the_remote_port_must_be_a_free_user_port() {
        assert_eq!(parse_remote_port(" 51736 "), Some(51736));
        assert_eq!(parse_remote_port("1024"), Some(1024));
        for bad in ["", "80", "1023", "65536", "-1", "abc"] {
            assert_eq!(parse_remote_port(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_saved_limit_shows_in_the_unit_that_fits() {
        assert_eq!(split_speed_limit(None), ("0".to_owned(), SpeedUnit::Kb));
        assert_eq!(
            split_speed_limit(Some(3 * MIB)),
            ("3".to_owned(), SpeedUnit::Mb)
        );
        assert_eq!(
            split_speed_limit(Some(1536 * KIB)),
            ("1536".to_owned(), SpeedUnit::Kb)
        );
    }

    fn draft() -> Draft {
        Draft {
            dir: Some(PathBuf::from("/tmp/dl")),
            limit_text: "3".to_owned(),
            speed_text: "2".to_owned(),
            speed_unit: SpeedUnit::Mb,
            stop_sharing: false,
            clipboard_watch: true,
            close_to_tray: false,
            notifications: true,
            update_check: true,
            video_browser: None,
            sort_downloads: false,
            theme: Theme::Dark,
            remote_enabled: false,
            remote_port_text: "51736".to_owned(),
        }
    }

    #[test]
    fn a_good_draft_becomes_values() {
        let values = draft().to_values().expect("values");
        assert_eq!(values.limit, 3);
        assert_eq!(values.speed_limit, Some(2 * MIB));
        assert_eq!(values.remote_port, 51736);
    }

    #[test]
    fn a_bad_field_gives_its_own_message() {
        let mut bad = draft();
        bad.speed_text = "x".to_owned();
        assert_eq!(bad.to_values(), Err(SPEED_LIMIT_ERROR.to_owned()));
        let mut bad = draft();
        bad.limit_text = "0".to_owned();
        assert!(bad.to_values().is_err_and(|m| m.starts_with("Run at once")));
        let mut bad = draft();
        bad.remote_port_text = "80".to_owned();
        assert!(bad.to_values().is_err_and(|m| m.contains("port")));
        let mut bad = draft();
        bad.dir = None;
        assert_eq!(bad.to_values(), Err(NO_FOLDER_TEXT.to_owned()));
    }
}
