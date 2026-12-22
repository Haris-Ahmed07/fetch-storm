//! Persisted user settings. Each getter falls back to a safe default when the read fails.

use fetchstorm_core::engine::lock_store;
use fetchstorm_core::model::{CookieBrowser, Theme};
use fetchstorm_core::store::DEFAULT_MAX_PARALLEL;

use super::types::Services;

impl Services {
    /// The colour theme. A failed read falls back to dark.
    pub fn theme(&self) -> Theme {
        lock_store(&self.store).theme().unwrap_or_default()
    }

    /// Saves the colour theme.
    pub fn save_theme(&self, theme: Theme) -> Result<(), String> {
        lock_store(&self.store)
            .set_theme(theme)
            .map_err(|e| e.to_string())
    }

    /// The speed limit for all downloads together in bytes per second, or `None` when off.
    pub fn speed_limit(&self) -> Option<u64> {
        lock_store(&self.store).speed_limit().unwrap_or(None)
    }

    /// Saves the speed limit and applies it to running jobs. `None` removes the limit.
    pub fn save_speed_limit(&self, limit: Option<u64>) -> Result<(), String> {
        lock_store(&self.store)
            .set_speed_limit(limit)
            .map_err(|e| e.to_string())?;
        self.bandwidth.set_global_limit(limit);
        self.torrents.set_download_limit(limit);
        Ok(())
    }

    /// How many downloads run at once. A failed read falls back to the default.
    pub fn max_parallel(&self) -> usize {
        lock_store(&self.store)
            .max_parallel()
            .unwrap_or(DEFAULT_MAX_PARALLEL)
    }

    /// Saves how many downloads run at once. The store checks the range.
    pub fn save_max_parallel(&self, count: usize) -> Result<(), String> {
        lock_store(&self.store)
            .set_max_parallel(count)
            .map_err(|e| e.to_string())
    }

    /// Whether a finished torrent stops seeding. A failed read falls back to on.
    pub fn stop_sharing_when_done(&self) -> bool {
        lock_store(&self.store)
            .stop_sharing_when_done()
            .unwrap_or(true)
    }

    /// Saves whether a finished torrent stops seeding.
    pub fn save_stop_sharing_when_done(&self, stop: bool) -> Result<(), String> {
        lock_store(&self.store)
            .set_stop_sharing_when_done(stop)
            .map_err(|e| e.to_string())
    }

    /// The browser whose login videos use. A failed read falls back to none.
    pub fn cookie_browser(&self) -> Option<CookieBrowser> {
        lock_store(&self.store).cookie_browser().ok().flatten()
    }

    /// Saves the browser whose login videos use.
    pub fn save_cookie_browser(&self, browser: Option<CookieBrowser>) -> Result<(), String> {
        lock_store(&self.store)
            .set_cookie_browser(browser)
            .map_err(|e| e.to_string())
    }

    /// Whether new downloads go into category folders. A failed read falls back to off.
    pub fn sort_downloads_enabled(&self) -> bool {
        lock_store(&self.store).sort_downloads().unwrap_or(false)
    }

    /// Saves whether new downloads go into category folders.
    pub fn save_sort_downloads(&self, on: bool) -> Result<(), String> {
        lock_store(&self.store)
            .set_sort_downloads(on)
            .map_err(|e| e.to_string())
    }

    /// Whether the clipboard is watched for links. A failed read falls back to off.
    pub fn clipboard_watch_enabled(&self) -> bool {
        lock_store(&self.store).clipboard_watch().unwrap_or(false)
    }

    /// Saves whether the clipboard is watched for links.
    pub fn save_clipboard_watch(&self, on: bool) -> Result<(), String> {
        lock_store(&self.store)
            .set_clipboard_watch(on)
            .map_err(|e| e.to_string())
    }

    /// Whether closing the window hides it to the tray. A failed read falls back to off,
    /// so the close button quits.
    pub fn close_to_tray_enabled(&self) -> bool {
        lock_store(&self.store).close_to_tray().unwrap_or(false)
    }

    /// Saves whether closing the window hides it to the tray.
    pub fn save_close_to_tray(&self, on: bool) -> Result<(), String> {
        lock_store(&self.store)
            .set_close_to_tray(on)
            .map_err(|e| e.to_string())
    }

    /// Whether a finished or failed download shows a notification. A failed read falls back to on.
    pub fn notifications_enabled(&self) -> bool {
        lock_store(&self.store).notifications().unwrap_or(true)
    }

    /// Saves whether a finished or failed download shows a notification.
    pub fn save_notifications(&self, on: bool) -> Result<(), String> {
        lock_store(&self.store)
            .set_notifications(on)
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use fetchstorm_core::model::CookieBrowser;
    use fetchstorm_core::store::Store;

    use super::super::test_support::services_with;

    #[tokio::test]
    async fn the_speed_limit_is_saved_and_reaches_the_allocator() {
        let services = services_with(Store::open_in_memory().expect("store"));
        assert_eq!(services.speed_limit(), None);

        services.save_speed_limit(Some(300 * 1024)).expect("save");
        assert_eq!(services.speed_limit(), Some(300 * 1024));
        assert_eq!(services.bandwidth.global_limit(), Some(300 * 1024));

        services.save_speed_limit(None).expect("save");
        assert_eq!(services.speed_limit(), None);
        assert_eq!(services.bandwidth.global_limit(), None);
    }

    #[tokio::test]
    async fn the_capture_toggles_are_saved() {
        let services = services_with(Store::open_in_memory().expect("store"));
        assert!(!services.clipboard_watch_enabled());
        assert!(!services.close_to_tray_enabled());
        assert!(services.notifications_enabled());

        services.save_clipboard_watch(true).expect("save");
        services.save_close_to_tray(true).expect("save");
        services.save_notifications(false).expect("save");
        assert!(services.clipboard_watch_enabled());
        assert!(services.close_to_tray_enabled());
        assert!(!services.notifications_enabled());
    }

    #[tokio::test]
    async fn the_video_login_and_folder_sorting_settings_are_saved() {
        let services = services_with(Store::open_in_memory().expect("store"));
        assert_eq!(services.cookie_browser(), None);
        assert!(!services.sort_downloads_enabled());

        services
            .save_cookie_browser(Some(CookieBrowser::Vivaldi))
            .expect("save");
        services.save_sort_downloads(true).expect("save");
        assert_eq!(services.cookie_browser(), Some(CookieBrowser::Vivaldi));
        assert!(services.sort_downloads_enabled());

        services.save_cookie_browser(None).expect("save");
        services.save_sort_downloads(false).expect("save");
        assert_eq!(services.cookie_browser(), None);
        assert!(!services.sort_downloads_enabled());
    }

    #[tokio::test]
    async fn the_run_at_once_limit_is_saved_and_checked() {
        let services = services_with(Store::open_in_memory().expect("store"));
        assert_eq!(services.max_parallel(), 3);

        services.save_max_parallel(5).expect("save");
        assert_eq!(services.max_parallel(), 5);
        assert!(services.save_max_parallel(11).is_err());
    }

    #[tokio::test]
    async fn stop_sharing_is_on_until_the_user_turns_it_off() {
        let services = services_with(Store::open_in_memory().expect("store"));
        assert!(services.stop_sharing_when_done());

        services.save_stop_sharing_when_done(false).expect("save");

        assert!(!services.stop_sharing_when_done());
    }
}
