//! The system tray icon and the decision about what closing the window does.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::AtomicBool;

use dioxus::desktop::trayicon::menu::{Menu, MenuItem, PredefinedMenuItem};
use dioxus::desktop::trayicon::{Icon, TrayIcon, TrayIconBuilder};
use dioxus::desktop::WindowCloseBehaviour;

use crate::diagnostics::warn_once;

const TOOLTIP: &str = "FetchStorm";
const ICON_PNG: &[u8] = include_bytes!("../icons/32x32.png");
const SHOW_ID: &str = "show";
const PAUSE_ALL_ID: &str = "pause-all";
const RESUME_ALL_ID: &str = "resume-all";
const QUIT_ID: &str = "quit";

static TRAY_WARNED: AtomicBool = AtomicBool::new(false);

/// What the user asked for through the tray menu or a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellCommand {
    Show,
    PauseAll,
    ResumeAll,
    /// Quit, but ask first when downloads run.
    Quit,
    /// Quit now. The user already confirmed, or nothing runs.
    QuitNow,
}

/// Maps a tray menu item id to its command.
pub fn command_for_menu_id(id: &str) -> Option<ShellCommand> {
    match id {
        SHOW_ID => Some(ShellCommand::Show),
        PAUSE_ALL_ID => Some(ShellCommand::PauseAll),
        RESUME_ALL_ID => Some(ShellCommand::ResumeAll),
        QUIT_ID => Some(ShellCommand::Quit),
        _ => None,
    }
}

/// Closing hides the window only if the user wants it and a tray icon exists
/// to bring it back. Without the tray, a hidden window could not be reached.
pub fn close_behavior(close_to_tray: bool, tray_available: bool) -> WindowCloseBehaviour {
    if close_to_tray && tray_available {
        WindowCloseBehaviour::WindowHides
    } else {
        WindowCloseBehaviour::WindowCloses
    }
}

/// What the close button does when the window is not hiding to the tray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseDecision {
    /// The window hides and the jobs keep running.
    Hide,
    /// Downloads run, so the user must confirm before the app quits.
    AskFirst,
    /// Nothing runs. The app quits at once.
    Quit,
}

/// Decides what the close button does. `hides` comes from [`close_behavior`].
pub fn close_decision(hides: bool, running_downloads: usize) -> CloseDecision {
    if hides {
        CloseDecision::Hide
    } else if running_downloads > 0 {
        CloseDecision::AskFirst
    } else {
        CloseDecision::Quit
    }
}

/// Decodes the tray icon from the embedded PNG.
fn icon() -> Result<Icon, String> {
    let image = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let (width, height) = image.dimensions();
    Icon::from_rgba(image.into_raw(), width, height).map_err(|e| e.to_string())
}

/// Builds the tray icon with its menu.
fn build() -> Result<TrayIcon, String> {
    let menu = Menu::new();
    let items = [
        MenuItem::with_id(SHOW_ID, "Show FetchStorm", true, None),
        MenuItem::with_id(PAUSE_ALL_ID, "Pause all", true, None),
        MenuItem::with_id(RESUME_ALL_ID, "Resume all", true, None),
        MenuItem::with_id(QUIT_ID, "Quit", true, None),
    ];
    let separator = PredefinedMenuItem::separator();
    menu.append_items(&[
        &items[0], &separator, &items[1], &items[2], &separator, &items[3],
    ])
    .map_err(|e| e.to_string())?;
    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(TOOLTIP)
        .with_icon(icon()?)
        .build()
        .map_err(|e| e.to_string())
}

/// Creates the tray icon. Call it on the UI thread. Keep the result alive: the
/// icon goes away when it is dropped. `None` means the tray is not available,
/// for example on Linux without libayatana-appindicator. That is logged once.
pub fn create() -> Option<TrayIcon> {
    // The Linux tray library panics, not errs, when its system library is missing.
    let built = catch_unwind(AssertUnwindSafe(build))
        .unwrap_or_else(|_| Err("the system tray library is missing".to_owned()));
    match built {
        Ok(tray) => Some(tray),
        Err(message) => {
            warn_once(
                &TRAY_WARNED,
                &format!("no tray icon, closing the window will quit: {message}"),
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_map_to_commands() {
        assert_eq!(command_for_menu_id("show"), Some(ShellCommand::Show));
        assert_eq!(
            command_for_menu_id("pause-all"),
            Some(ShellCommand::PauseAll)
        );
        assert_eq!(
            command_for_menu_id("resume-all"),
            Some(ShellCommand::ResumeAll)
        );
        assert_eq!(command_for_menu_id("quit"), Some(ShellCommand::Quit));
        assert_eq!(command_for_menu_id("other"), None);
    }

    #[test]
    fn closing_hides_only_with_the_setting_and_a_tray() {
        assert_eq!(
            close_behavior(true, true),
            WindowCloseBehaviour::WindowHides
        );
        assert_eq!(
            close_behavior(true, false),
            WindowCloseBehaviour::WindowCloses
        );
        assert_eq!(
            close_behavior(false, true),
            WindowCloseBehaviour::WindowCloses
        );
        assert_eq!(
            close_behavior(false, false),
            WindowCloseBehaviour::WindowCloses
        );
    }

    #[test]
    fn closing_asks_only_when_downloads_run_and_the_window_does_not_hide() {
        assert_eq!(close_decision(true, 3), CloseDecision::Hide);
        assert_eq!(close_decision(true, 0), CloseDecision::Hide);
        assert_eq!(close_decision(false, 2), CloseDecision::AskFirst);
        assert_eq!(close_decision(false, 0), CloseDecision::Quit);
    }

    #[test]
    fn the_tray_icon_file_decodes() {
        assert!(icon().is_ok());
    }
}
