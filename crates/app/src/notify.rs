//! Desktop notifications for a download that ended.

use std::sync::atomic::AtomicBool;
use std::thread;

use fetchstorm_core::model::{Download, Status};
use notify_rust::Notification;

use crate::diagnostics::warn_once;

const APP_NAME: &str = "FetchStorm";
const COMPLETED_TITLE: &str = "Download complete";
const FAILED_TITLE: &str = "Download failed";
const UNKNOWN_ERROR: &str = "Unknown error";
#[cfg(all(unix, not(target_os = "macos")))]
const OPEN_ACTION: &str = "default";

static NOTIFY_WARNED: AtomicBool = AtomicBool::new(false);

/// Title and text for a download that ended, or `None` if it did not end.
pub fn message_for(download: &Download) -> Option<(&'static str, String)> {
    match download.status {
        Status::Completed => Some((COMPLETED_TITLE, download.file_name.clone())),
        Status::Failed => {
            let reason = download.error.as_deref().unwrap_or(UNKNOWN_ERROR);
            Some((FAILED_TITLE, format!("{}: {reason}", download.file_name)))
        }
        Status::Queued | Status::Downloading | Status::Paused => None,
    }
}

/// Shows a notification on its own thread, so a slow or missing notification
/// service never holds a job. `on_open` runs if the user clicks it and the
/// platform reports clicks. Only Linux does.
pub fn send(title: &'static str, body: String, on_open: impl FnOnce() + Send + 'static) {
    let spawned = thread::Builder::new()
        .name("notify".to_owned())
        .spawn(move || show(title, &body, on_open));
    if let Err(error) = spawned {
        warn_once(
            &NOTIFY_WARNED,
            &format!("cannot show notifications: {error}"),
        );
    }
}

/// Shows a desktop notification and runs `on_open` when the user clicks it, where the platform supports that.
#[cfg(all(unix, not(target_os = "macos")))]
fn show(title: &str, body: &str, on_open: impl FnOnce()) {
    let shown = Notification::new()
        .appname(APP_NAME)
        .summary(title)
        .body(body)
        .action(OPEN_ACTION, "Open")
        .show();
    match shown {
        // This waits until the notification closes, which is why it has its own thread.
        Ok(handle) => handle.wait_for_action(|action| {
            if action == OPEN_ACTION {
                on_open();
            }
        }),
        Err(error) => warn_once(
            &NOTIFY_WARNED,
            &format!("cannot show notifications: {error}"),
        ),
    }
}

/// Shows a desktop notification and runs `on_open` when the user clicks it, where the platform supports that.
#[cfg(not(all(unix, not(target_os = "macos"))))]
fn show(title: &str, body: &str, _on_open: impl FnOnce()) {
    if let Err(error) = Notification::new()
        .appname(APP_NAME)
        .summary(title)
        .body(body)
        .show()
    {
        warn_once(
            &NOTIFY_WARNED,
            &format!("cannot show notifications: {error}"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::test_support::sample_download;

    #[test]
    fn a_completed_download_has_a_message() {
        let (title, body) = message_for(&sample_download(Status::Completed)).expect("message");
        assert_eq!(title, COMPLETED_TITLE);
        assert_eq!(body, "a.zip");
    }

    #[test]
    fn a_failed_download_names_the_reason() {
        let mut download = sample_download(Status::Failed);
        download.error = Some("disk full".to_owned());
        let (title, body) = message_for(&download).expect("message");
        assert_eq!(title, FAILED_TITLE);
        assert_eq!(body, "a.zip: disk full");
    }

    #[test]
    fn a_paused_or_running_download_has_no_message() {
        for status in [Status::Queued, Status::Downloading, Status::Paused] {
            assert!(message_for(&sample_download(status)).is_none());
        }
    }
}
