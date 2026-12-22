//! Window and desktop helpers used by the application shell.

use chrono::{Datelike, Timelike};
use dioxus::desktop::DesktopContext;
use dioxus::prelude::*;
use fetchstorm_core::model::Theme;
use fetchstorm_core::schedule::{Moment, TimeOfDay};

use super::constants::SECONDS_PER_MINUTE;

/// Puts the theme on the root element. The CSS picks its colours from the attribute,
/// so the change shows at once. The value comes from a fixed list.
pub(super) fn apply_theme(theme: Theme) {
    // Nothing reads a result, so the handle is not needed.
    document::eval(&format!(
        "document.documentElement.setAttribute('data-theme', '{}');",
        theme.as_str()
    ));
}

/// Shows the window again, for example from the tray or a notification.
pub(super) fn bring_to_front(window: &DesktopContext) {
    window.set_visible(true);
    window.set_minimized(false);
    window.set_focus();
}

/// The local weekday and time, plus a stamp that changes every minute.
pub(super) fn local_moment() -> Option<(Moment, i64)> {
    let now = chrono::Local::now();
    let weekday = u8::try_from(now.weekday().num_days_from_monday()).ok()?;
    let minutes = u16::try_from(now.hour() * 60 + now.minute()).ok()?;
    let moment = Moment {
        weekday,
        time: TimeOfDay::from_minutes(minutes)?,
    };
    Some((moment, now.timestamp() / SECONDS_PER_MINUTE))
}

/// The question the clipboard popup asks about the copied links.
pub(super) fn clipboard_question(count: usize) -> String {
    if count == 1 {
        "Download 1 link?".to_owned()
    } else {
        format!("Download {count} links?")
    }
}
