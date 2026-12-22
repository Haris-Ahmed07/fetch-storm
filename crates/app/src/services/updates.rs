//! The check for a newer release and the banner state around it.

use std::sync::atomic::AtomicBool;

use fetchstorm_core::engine::lock_store;
use fetchstorm_core::update::{self, Release};

use super::types::Services;
use super::unix_now;
use crate::diagnostics::warn_once;

/// The update check runs once a start, so one warning is enough.
static UPDATE_WARNED: AtomicBool = AtomicBool::new(false);

/// Why the update check got no release.
#[derive(Debug)]
enum UpdateFailure {
    Check(update::UpdateError),
    Task(String),
}

impl std::fmt::Display for UpdateFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UpdateFailure::Check(error) => write!(f, "{error}"),
            UpdateFailure::Task(message) => write!(f, "{message}"),
        }
    }
}

impl UpdateFailure {
    /// A 404 means the repo has no release yet, which is normal and needs no log line.
    fn worth_a_warning(&self) -> bool {
        !matches!(self, UpdateFailure::Check(update::UpdateError::Status(404)))
    }
}

impl Services {
    /// Whether the app looks for a newer release. A failed read falls back to on.
    pub fn update_check_enabled(&self) -> bool {
        lock_store(&self.store).update_check().unwrap_or(true)
    }

    /// Saves whether the app looks for a newer release.
    pub fn save_update_check(&self, on: bool) -> Result<(), String> {
        lock_store(&self.store)
            .set_update_check(on)
            .map_err(|e| e.to_string())
    }

    /// The release to offer: newer than this app, not dismissed, and the check is on.
    pub fn pending_update(&self) -> Option<Release> {
        if !self.update_check_enabled() {
            return None;
        }
        let store = lock_store(&self.store);
        let (version_text, page_url) = store.latest_release().ok().flatten()?;
        let version = update::parse_tag(&version_text).ok()?;
        let current = update::parse_tag(update::CURRENT_VERSION).ok()?;
        let dismissed = store.dismissed_update().ok().flatten();
        let offer =
            update::is_newer(&version, &current) && dismissed.as_deref() != Some(&version_text);
        offer.then_some(Release { version, page_url })
    }

    /// Asks GitHub for the latest release, at most once a day. Every failure is
    /// silent, because a missing network or repo must not bother the user.
    pub async fn check_for_update(&self, url: &str) {
        let now = unix_now();
        {
            let store = lock_store(&self.store);
            let due = update::check_due(store.update_checked_at().ok().flatten(), now);
            // The guard is held here, so read the flag from it. Locking again would deadlock.
            if !store.update_check().unwrap_or(true) || !due {
                return;
            }
            // The attempt counts even when it fails, so a broken network is not retried at once.
            drop(store.set_update_checked_at(now));
        }
        let url = url.to_owned();
        let outcome = match self
            .handle
            .spawn(async move { update::fetch_latest(&url).await })
            .await
        {
            Ok(result) => result.map_err(UpdateFailure::Check),
            Err(error) => Err(UpdateFailure::Task(error.to_string())),
        };
        match outcome {
            Ok(release) => {
                let version = release.version.to_string();
                drop(lock_store(&self.store).set_latest_release(&version, &release.page_url));
            }
            Err(failure) if failure.worth_a_warning() => {
                warn_once(&UPDATE_WARNED, &format!("update check failed: {failure}"));
            }
            Err(_) => {}
        }
    }

    /// Hides the banner until a newer version comes out.
    pub fn dismiss_update(&self, release: &Release) -> Result<(), String> {
        lock_store(&self.store)
            .set_dismissed_update(&release.version.to_string())
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::services_with;
    use super::*;
    use fetchstorm_core::store::Store;

    #[tokio::test]
    async fn a_dismissed_or_old_release_is_not_offered() {
        let services = services_with(Store::open_in_memory().expect("store"));
        assert!(services.pending_update().is_none());

        lock_store(&services.store)
            .set_latest_release("999.0.0", "https://example.com/r")
            .expect("save");
        let release = services.pending_update().expect("offered");
        assert_eq!(release.page_url, "https://example.com/r");

        services.dismiss_update(&release).expect("dismiss");
        assert!(services.pending_update().is_none());

        lock_store(&services.store)
            .set_latest_release("999.1.0", "https://example.com/r2")
            .expect("save");
        assert!(
            services.pending_update().is_some(),
            "a newer version shows again"
        );

        lock_store(&services.store)
            .set_latest_release("0.0.1", "https://example.com/old")
            .expect("save");
        assert!(services.pending_update().is_none());
    }

    #[tokio::test]
    async fn a_failed_update_check_is_silent_and_counts_as_a_try() {
        let services = services_with(Store::open_in_memory().expect("store"));
        // Port 1 refuses connections, like a machine without network.
        services.check_for_update("http://127.0.0.1:1/latest").await;
        assert!(services.pending_update().is_none());
        let checked = lock_store(&services.store)
            .update_checked_at()
            .expect("read");
        assert!(checked.is_some());
    }

    #[test]
    fn a_missing_release_is_not_worth_a_warning_but_other_failures_are() {
        use update::UpdateError;
        let status = |code| UpdateFailure::Check(UpdateError::Status(code));
        assert!(!status(404).worth_a_warning());
        assert!(status(500).worth_a_warning());
        assert!(status(403).worth_a_warning());
        assert!(UpdateFailure::Task("panicked".to_owned()).worth_a_warning());
    }

    #[tokio::test]
    async fn no_update_call_is_made_when_the_check_is_off() {
        let services = services_with(Store::open_in_memory().expect("store"));
        services.save_update_check(false).expect("save");
        services.check_for_update("http://127.0.0.1:1/latest").await;
        let checked = lock_store(&services.store)
            .update_checked_at()
            .expect("read");
        assert_eq!(checked, None);
    }

    #[tokio::test]
    async fn turning_updates_off_hides_the_release() {
        let services = services_with(Store::open_in_memory().expect("store"));
        lock_store(&services.store)
            .set_latest_release("999.0.0", "https://example.com/r")
            .expect("save");
        services.save_update_check(false).expect("save");
        assert!(services.pending_update().is_none());
    }
}
