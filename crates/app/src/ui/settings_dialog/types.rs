//! Types of the settings dialog.

use std::path::PathBuf;

use fetchstorm_core::model::{CookieBrowser, Theme};

use super::constants::{KIB, MIB, UNIT_KB, UNIT_MB};
use crate::ui::components::icon;

/// The unit next to the speed limit field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SpeedUnit {
    Kb,
    Mb,
}

impl SpeedUnit {
    /// The size of the unit in bytes.
    pub(super) fn bytes(self) -> u64 {
        match self {
            SpeedUnit::Kb => KIB,
            SpeedUnit::Mb => MIB,
        }
    }

    /// The text shown for the value.
    pub(super) fn label(self) -> &'static str {
        match self {
            SpeedUnit::Kb => UNIT_KB,
            SpeedUnit::Mb => UNIT_MB,
        }
    }
}

/// A page of the settings dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    General,
    Downloads,
    Video,
    Browser,
    Phone,
}

impl Section {
    pub(super) const ALL: [Section; 5] = [
        Section::General,
        Section::Downloads,
        Section::Video,
        Section::Browser,
        Section::Phone,
    ];

    /// The text shown for the value.
    pub(super) fn label(self) -> &'static str {
        match self {
            Section::General => "General",
            Section::Downloads => "Downloads",
            Section::Video => "Video",
            Section::Browser => "Browser",
            Section::Phone => "Phone remote",
        }
    }

    /// The icon path of the page.
    pub(super) fn icon(self) -> &'static str {
        match self {
            Section::General => icon::SLIDERS,
            Section::Downloads => icon::DOWNLOAD,
            Section::Video => icon::VIDEO,
            Section::Browser => icon::GLOBE,
            Section::Phone => icon::PHONE,
        }
    }
}

/// Everything the dialog can change.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsValues {
    pub dir: PathBuf,
    pub limit: usize,
    /// Bytes per second for all downloads together. `None` is no limit.
    pub speed_limit: Option<u64>,
    pub stop_sharing: bool,
    pub clipboard_watch: bool,
    pub close_to_tray: bool,
    pub notifications: bool,
    pub update_check: bool,
    /// The browser whose login video downloads use. `None` is no login.
    pub video_browser: Option<CookieBrowser>,
    /// Whether new downloads are saved in a folder named after their category.
    pub sort_downloads: bool,
    pub theme: Theme,
    pub remote_enabled: bool,
    pub remote_port: u16,
}
