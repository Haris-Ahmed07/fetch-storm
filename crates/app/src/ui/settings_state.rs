//! The signals that mirror the saved settings, and the logic that loads and saves them.

use std::path::PathBuf;

use dioxus::prelude::*;
use fetchstorm_core::model::{CookieBrowser, Theme};
use fetchstorm_core::update::Release;

use super::settings_dialog::SettingsValues;
use crate::services::{RemoteInfo, Services};

/// The settings the dialog shows, plus the state of its save button.
#[derive(Clone, Copy)]
pub(super) struct SettingsState {
    pub default_dir: Signal<Option<PathBuf>>,
    pub max_parallel: Signal<usize>,
    pub speed_limit: Signal<Option<u64>>,
    pub stop_sharing: Signal<bool>,
    pub clipboard_watch: Signal<bool>,
    pub close_to_tray: Signal<bool>,
    pub notifications: Signal<bool>,
    pub update_check: Signal<bool>,
    pub video_browser: Signal<Option<CookieBrowser>>,
    pub sort_downloads: Signal<bool>,
    pub theme: Signal<Theme>,
    pub remote_enabled: Signal<bool>,
    pub remote_port: Signal<u16>,
    pub remote_info: Signal<Option<RemoteInfo>>,
    /// Why the phone remote is not running, when it should be.
    pub remote_error: Signal<Option<String>>,
    pub error: Signal<Option<String>>,
    pub saving: Signal<bool>,
    pub visible: Signal<bool>,
}

impl SettingsState {
    /// Reads every setting from the store again and opens the dialog.
    pub fn open(mut self, services: &Services) {
        self.max_parallel.set(services.max_parallel());
        self.speed_limit.set(services.speed_limit());
        self.stop_sharing.set(services.stop_sharing_when_done());
        self.clipboard_watch.set(services.clipboard_watch_enabled());
        self.close_to_tray.set(services.close_to_tray_enabled());
        self.notifications.set(services.notifications_enabled());
        self.update_check.set(services.update_check_enabled());
        self.video_browser.set(services.cookie_browser());
        self.sort_downloads.set(services.sort_downloads_enabled());
        self.theme.set(services.theme());
        self.remote_enabled.set(services.remote_enabled());
        self.remote_port.set(services.remote_port());
        self.remote_info.set(services.remote_info());
        self.default_dir.set(services.default_download_dir());
        self.error.set(None);
        self.visible.set(true);
    }

    /// Saves the values, applies the phone remote change and closes the dialog.
    /// A failure stays in the dialog as an error.
    pub async fn save(
        mut self,
        services: Services,
        values: SettingsValues,
        mut pending_update: Signal<Option<Release>>,
        mut queue_tick: Signal<u32>,
    ) {
        if (self.saving)() {
            return;
        }
        self.saving.set(true);
        self.error.set(None);
        let saved = match services.save_default_download_dir(values.dir.clone()).await {
            Ok(()) => services
                .save_max_parallel(values.limit)
                .and_then(|()| services.save_speed_limit(values.speed_limit))
                .and_then(|()| services.save_stop_sharing_when_done(values.stop_sharing))
                .and_then(|()| services.save_clipboard_watch(values.clipboard_watch))
                .and_then(|()| services.save_close_to_tray(values.close_to_tray))
                .and_then(|()| services.save_notifications(values.notifications))
                .and_then(|()| services.save_update_check(values.update_check))
                .and_then(|()| services.save_cookie_browser(values.video_browser))
                .and_then(|()| services.save_sort_downloads(values.sort_downloads))
                .and_then(|()| services.save_theme(values.theme))
                .and_then(|()| services.save_remote(values.remote_enabled, values.remote_port)),
            Err(message) => Err(message),
        };
        // The server starts, stops or moves only after the settings are saved.
        let mut remote_error = None;
        let saved = match saved {
            Ok(()) => {
                let applied = services
                    .apply_remote(values.remote_enabled, values.remote_port)
                    .await;
                remote_error = applied.as_ref().err().cloned();
                applied
            }
            Err(message) => Err(message),
        };
        self.remote_error.set(remote_error);
        self.remote_info.set(services.remote_info());
        match saved {
            Ok(()) => {
                self.default_dir.set(Some(values.dir));
                self.max_parallel.set(values.limit);
                self.speed_limit.set(values.speed_limit);
                self.stop_sharing.set(values.stop_sharing);
                self.clipboard_watch.set(values.clipboard_watch);
                self.close_to_tray.set(values.close_to_tray);
                self.notifications.set(values.notifications);
                self.update_check.set(values.update_check);
                self.video_browser.set(values.video_browser);
                self.sort_downloads.set(values.sort_downloads);
                self.theme.set(values.theme);
                self.remote_enabled.set(values.remote_enabled);
                self.remote_port.set(values.remote_port);
                pending_update.set(services.pending_update());
                self.visible.set(false);
                // A higher limit may free slots for queued downloads.
                queue_tick += 1;
            }
            Err(message) => self.error.set(Some(message)),
        }
        self.saving.set(false);
    }
}
