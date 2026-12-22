//! App settings kept in the `settings` table.

use std::path::{Path, PathBuf};

use super::constants::{
    CLIPBOARD_WATCH_KEY, CLOSE_TO_TRAY_KEY, COOKIE_BROWSER_KEY, DEFAULT_DOWNLOAD_DIR_KEY,
    DEFAULT_MAX_PARALLEL, DEFAULT_REMOTE_PORT, FLAG_OFF, INSTANCE_ID_KEY, MAX_MAX_PARALLEL,
    MAX_PAIRED_BROWSERS, MAX_PARALLEL_KEY, MIN_MAX_PARALLEL, MIN_REMOTE_PORT, NOTIFICATIONS_KEY,
    PAIRED_TOKENS_KEY, REMOTE_ENABLED_KEY, REMOTE_PORT_KEY, SCHEDULE_DAYS_KEY, SCHEDULE_FINISH_KEY,
    SCHEDULE_START_KEY, SCHEDULE_START_ON_KEY, SCHEDULE_STOP_KEY, SCHEDULE_STOP_ON_KEY,
    SORT_DOWNLOADS_KEY, SPEED_LIMIT_KEY, STOP_SHARING_KEY, THEME_KEY, UPDATE_CHECKED_AT_KEY,
    UPDATE_CHECK_KEY, UPDATE_DISMISSED_KEY, UPDATE_URL_KEY, UPDATE_VERSION_KEY,
};
use super::types::{Result, StoreError};
use super::Store;
use crate::model::{CookieBrowser, Theme};
use crate::schedule::{FinishAction, Schedule, TimeOfDay};

impl Store {
    /// Returns the folder the user chose as default, if any. It may no longer exist.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn default_download_dir(&self) -> Result<Option<PathBuf>> {
        Ok(self.setting(DEFAULT_DOWNLOAD_DIR_KEY)?.map(PathBuf::from))
    }

    /// Saves the default download folder.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::InvalidValue`] when the path is not valid UTF-8.
    pub fn set_default_download_dir(&self, dir: &Path) -> Result<()> {
        let text = dir.to_str().ok_or_else(|| StoreError::InvalidValue {
            column: DEFAULT_DOWNLOAD_DIR_KEY,
            value: dir.to_string_lossy().into_owned(),
        })?;
        self.set_setting(DEFAULT_DOWNLOAD_DIR_KEY, text)
    }

    /// Returns whether a finished torrent stops seeding. On unless the user turned it off.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn stop_sharing_when_done(&self) -> Result<bool> {
        Ok(self
            .setting(STOP_SHARING_KEY)?
            .is_none_or(|text| text != FLAG_OFF))
    }

    /// Saves whether a finished torrent stops seeding.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_stop_sharing_when_done(&self, stop: bool) -> Result<()> {
        self.set_flag(STOP_SHARING_KEY, stop)
    }

    /// Returns whether the app looks at the clipboard for links. Off until the user turns it on.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn clipboard_watch(&self) -> Result<bool> {
        self.flag(CLIPBOARD_WATCH_KEY, false)
    }

    /// Saves whether the app looks at the clipboard for links.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_clipboard_watch(&self, on: bool) -> Result<()> {
        self.set_flag(CLIPBOARD_WATCH_KEY, on)
    }

    /// Returns whether closing the window hides it to the tray. Off until the user turns it on,
    /// so the close button quits the app.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn close_to_tray(&self) -> Result<bool> {
        self.flag(CLOSE_TO_TRAY_KEY, false)
    }

    /// Saves whether closing the window hides it to the tray.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_close_to_tray(&self, on: bool) -> Result<()> {
        self.set_flag(CLOSE_TO_TRAY_KEY, on)
    }

    /// Returns whether a finished or failed download shows a notification. On unless turned off.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn notifications(&self) -> Result<bool> {
        self.flag(NOTIFICATIONS_KEY, true)
    }

    /// Saves whether a finished or failed download shows a notification.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_notifications(&self, on: bool) -> Result<()> {
        self.set_flag(NOTIFICATIONS_KEY, on)
    }

    /// Returns the saved schedule. A missing or damaged value falls back to its default.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn schedule(&self) -> Result<Schedule> {
        let default = Schedule::default();
        let time = |key: &str, fallback: TimeOfDay| -> Result<TimeOfDay> {
            Ok(self
                .setting(key)?
                .and_then(|text| TimeOfDay::parse(&text))
                .unwrap_or(fallback))
        };
        Ok(Schedule {
            start_enabled: self.flag(SCHEDULE_START_ON_KEY, default.start_enabled)?,
            start: time(SCHEDULE_START_KEY, default.start)?,
            stop_enabled: self.flag(SCHEDULE_STOP_ON_KEY, default.stop_enabled)?,
            stop: time(SCHEDULE_STOP_KEY, default.stop)?,
            days: self
                .setting(SCHEDULE_DAYS_KEY)?
                .and_then(|text| Schedule::parse_days(&text))
                .unwrap_or(default.days),
            on_finish: self
                .setting(SCHEDULE_FINISH_KEY)?
                .and_then(|text| FinishAction::parse(&text))
                .unwrap_or(default.on_finish),
        })
    }

    /// Saves the schedule in one transaction.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_schedule(&self, schedule: &Schedule) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        self.set_flag(SCHEDULE_START_ON_KEY, schedule.start_enabled)?;
        self.set_setting(SCHEDULE_START_KEY, &schedule.start.to_string())?;
        self.set_flag(SCHEDULE_STOP_ON_KEY, schedule.stop_enabled)?;
        self.set_setting(SCHEDULE_STOP_KEY, &schedule.stop.to_string())?;
        self.set_setting(SCHEDULE_DAYS_KEY, &schedule.days_text())?;
        self.set_setting(SCHEDULE_FINISH_KEY, schedule.on_finish.as_str())?;
        tx.commit()?;
        Ok(())
    }

    /// Returns the browser whose login yt-dlp uses for videos, or `None` until the user
    /// picks one. A damaged value counts as none, so no unchecked text reaches the
    /// command line.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn cookie_browser(&self) -> Result<Option<CookieBrowser>> {
        Ok(self
            .setting(COOKIE_BROWSER_KEY)?
            .and_then(|text| CookieBrowser::parse(&text)))
    }

    /// Saves the cookie browser. `None` clears the choice.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_cookie_browser(&self, browser: Option<CookieBrowser>) -> Result<()> {
        self.set_setting(
            COOKIE_BROWSER_KEY,
            browser.map_or("", CookieBrowser::as_str),
        )
    }

    /// Returns whether new downloads go into a sub-folder named after their category.
    /// Off by default.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn sort_downloads(&self) -> Result<bool> {
        self.flag(SORT_DOWNLOADS_KEY, false)
    }

    /// Saves whether new downloads go into a category sub-folder.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_sort_downloads(&self, on: bool) -> Result<()> {
        self.set_flag(SORT_DOWNLOADS_KEY, on)
    }

    /// Returns the colour theme. A missing or damaged value means dark.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn theme(&self) -> Result<Theme> {
        Ok(self
            .setting(THEME_KEY)?
            .and_then(|text| Theme::parse(&text))
            .unwrap_or_default())
    }

    /// Saves the colour theme.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_theme(&self, theme: Theme) -> Result<()> {
        self.set_setting(THEME_KEY, theme.as_str())
    }

    /// Returns whether the phone remote runs. Off until the user turns it on.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn remote_enabled(&self) -> Result<bool> {
        self.flag(REMOTE_ENABLED_KEY, false)
    }

    /// Saves whether the phone remote runs.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_remote_enabled(&self, on: bool) -> Result<()> {
        self.set_flag(REMOTE_ENABLED_KEY, on)
    }

    /// Returns the port of the phone remote. A damaged value falls back to the default.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn remote_port(&self) -> Result<u16> {
        Ok(self
            .parsed_setting::<u16>(REMOTE_PORT_KEY)?
            .filter(|port| *port >= MIN_REMOTE_PORT)
            .unwrap_or(DEFAULT_REMOTE_PORT))
    }

    /// Saves the phone remote port.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::InvalidValue`] when the port is below [`MIN_REMOTE_PORT`].
    pub fn set_remote_port(&self, port: u16) -> Result<()> {
        if port < MIN_REMOTE_PORT {
            return Err(StoreError::InvalidValue {
                column: "phone_remote_port",
                value: port.to_string(),
            });
        }
        self.set_setting(REMOTE_PORT_KEY, &port.to_string())
    }

    /// Returns whether the app looks for a newer release at startup. On unless turned off.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn update_check(&self) -> Result<bool> {
        self.flag(UPDATE_CHECK_KEY, true)
    }

    /// Saves whether the app looks for a newer release at startup.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_update_check(&self, on: bool) -> Result<()> {
        self.set_flag(UPDATE_CHECK_KEY, on)
    }

    /// Returns the Unix time in seconds of the last update check, if any.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn update_checked_at(&self) -> Result<Option<i64>> {
        self.parsed_setting(UPDATE_CHECKED_AT_KEY)
    }

    /// Saves the Unix time in seconds of the last update check.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_update_checked_at(&self, unix_seconds: i64) -> Result<()> {
        self.set_setting(UPDATE_CHECKED_AT_KEY, &unix_seconds.to_string())
    }

    /// Returns the newest release the last check found, as version text and page URL.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn latest_release(&self) -> Result<Option<(String, String)>> {
        Ok(self
            .setting(UPDATE_VERSION_KEY)?
            .zip(self.setting(UPDATE_URL_KEY)?))
    }

    /// Saves the newest release found by an update check.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_latest_release(&self, version: &str, url: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        self.set_setting(UPDATE_VERSION_KEY, version)?;
        self.set_setting(UPDATE_URL_KEY, url)?;
        tx.commit()?;
        Ok(())
    }

    /// Returns the release version the user chose "Later" for.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn dismissed_update(&self) -> Result<Option<String>> {
        self.setting(UPDATE_DISMISSED_KEY)
    }

    /// Saves the release version the user chose "Later" for.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_dismissed_update(&self, version: &str) -> Result<()> {
        self.set_setting(UPDATE_DISMISSED_KEY, version)
    }

    /// Returns how many downloads run at once, clamped to the allowed range.
    /// Defaults to [`DEFAULT_MAX_PARALLEL`].
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn max_parallel(&self) -> Result<usize> {
        let saved = self.parsed_setting::<usize>(MAX_PARALLEL_KEY)?;
        Ok(saved
            .unwrap_or(DEFAULT_MAX_PARALLEL)
            .clamp(MIN_MAX_PARALLEL, MAX_MAX_PARALLEL))
    }

    /// Returns the speed limit for all downloads together, in bytes per second.
    /// `None` is off.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn speed_limit(&self) -> Result<Option<u64>> {
        Ok(self
            .parsed_setting::<u64>(SPEED_LIMIT_KEY)?
            .filter(|&bytes| bytes > 0))
    }

    /// Saves the speed limit in bytes per second. `None` turns it off.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_speed_limit(&self, limit: Option<u64>) -> Result<()> {
        self.set_setting(SPEED_LIMIT_KEY, &limit.unwrap_or(0).to_string())
    }

    /// Saves how many downloads run at once.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::InvalidValue`] when the count is outside
    /// [`MIN_MAX_PARALLEL`] to [`MAX_MAX_PARALLEL`].
    pub fn set_max_parallel(&self, count: usize) -> Result<()> {
        if !(MIN_MAX_PARALLEL..=MAX_MAX_PARALLEL).contains(&count) {
            return Err(StoreError::InvalidValue {
                column: MAX_PARALLEL_KEY,
                value: count.to_string(),
            });
        }
        self.set_setting(MAX_PARALLEL_KEY, &count.to_string())
    }

    /// Returns the random id of this install, or `None` before the first run made one.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn instance_id(&self) -> Result<Option<String>> {
        self.setting(INSTANCE_ID_KEY)
    }

    /// Saves the random id of this install.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn set_instance_id(&self, id: &str) -> Result<()> {
        self.set_setting(INSTANCE_ID_KEY, id)
    }

    /// Returns the token hashes of the paired browsers, oldest first.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn paired_tokens(&self) -> Result<Vec<String>> {
        Ok(self
            .setting(PAIRED_TOKENS_KEY)?
            .map(|text| text.lines().map(str::to_owned).collect())
            .unwrap_or_default())
    }

    /// Adds the hash of a new browser token. The oldest pairing goes when the list is full.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn add_paired_token(&self, hash: &str) -> Result<()> {
        let mut hashes = self.paired_tokens()?;
        hashes.push(hash.to_owned());
        let excess = hashes.len().saturating_sub(MAX_PAIRED_BROWSERS);
        hashes.drain(..excess);
        self.set_setting(PAIRED_TOKENS_KEY, &hashes.join("\n"))
    }

    /// Removes every paired browser. Each one has to pair again.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn clear_paired_tokens(&self) -> Result<()> {
        self.set_setting(PAIRED_TOKENS_KEY, "")
    }
}
