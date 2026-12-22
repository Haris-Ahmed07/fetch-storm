//! Store tests: settings.

use std::path::{Path, PathBuf};

use super::super::constants::*;
use super::super::*;
use crate::model::{CookieBrowser, Theme};
use crate::schedule::{FinishAction, Schedule, TimeOfDay};

#[test]
fn settings_start_empty_and_can_be_changed() {
    let store = Store::open_in_memory().expect("open");
    assert_eq!(store.default_download_dir().expect("get"), None);

    store
        .set_default_download_dir(Path::new("/data/one"))
        .expect("set");
    store
        .set_default_download_dir(Path::new("/data/two"))
        .expect("overwrite");

    assert_eq!(
        store.default_download_dir().expect("get"),
        Some(PathBuf::from("/data/two"))
    );
}

#[test]
fn the_speed_limit_is_off_until_set_and_zero_turns_it_off() {
    let store = Store::open_in_memory().expect("open");
    assert_eq!(store.speed_limit().expect("get"), None);

    store.set_speed_limit(Some(512 * 1024)).expect("set");
    assert_eq!(store.speed_limit().expect("get"), Some(512 * 1024));

    store.set_speed_limit(None).expect("set");
    assert_eq!(store.speed_limit().expect("get"), None);
}

#[test]
fn max_parallel_defaults_and_is_validated() {
    let store = Store::open_in_memory().expect("open");
    assert_eq!(store.max_parallel().expect("get"), 3);

    store.set_max_parallel(7).expect("set");
    assert_eq!(store.max_parallel().expect("get"), 7);
    assert!(store.set_max_parallel(0).is_err());
    assert!(store.set_max_parallel(11).is_err());
}

#[test]
fn the_cookie_browser_and_sort_settings_round_trip() {
    let store = Store::open_in_memory().expect("open");
    assert_eq!(store.cookie_browser().expect("read"), None);
    assert!(!store.sort_downloads().expect("read"));

    for browser in CookieBrowser::ALL {
        store.set_cookie_browser(Some(browser)).expect("write");
        assert_eq!(store.cookie_browser().expect("read"), Some(browser));
    }
    store.set_cookie_browser(None).expect("write");
    assert_eq!(store.cookie_browser().expect("read"), None);
    store.set_sort_downloads(true).expect("write");
    assert!(store.sort_downloads().expect("read"));
    store.set_sort_downloads(false).expect("write");
    assert!(!store.sort_downloads().expect("read"));
}

#[test]
fn a_damaged_cookie_browser_value_means_none() {
    let store = Store::open_in_memory().expect("open");
    store
        .set_setting(COOKIE_BROWSER_KEY, "chrome --exec=x")
        .expect("write");
    assert_eq!(store.cookie_browser().expect("read"), None);
}

#[test]
fn stop_sharing_is_on_by_default_and_can_be_turned_off() {
    let store = Store::open_in_memory().expect("open");
    assert!(store.stop_sharing_when_done().expect("read"));

    store.set_stop_sharing_when_done(false).expect("write");
    assert!(!store.stop_sharing_when_done().expect("read"));
    store.set_stop_sharing_when_done(true).expect("write");
    assert!(store.stop_sharing_when_done().expect("read"));
}

#[test]
fn the_capture_toggles_have_their_defaults_and_round_trip() {
    let store = Store::open_in_memory().expect("open");
    assert!(!store.clipboard_watch().expect("read"));
    assert!(!store.close_to_tray().expect("read"));
    assert!(store.notifications().expect("read"));

    store.set_clipboard_watch(true).expect("write");
    store.set_close_to_tray(true).expect("write");
    store.set_notifications(false).expect("write");
    assert!(store.clipboard_watch().expect("read"));
    assert!(store.close_to_tray().expect("read"));
    assert!(!store.notifications().expect("read"));

    store.set_clipboard_watch(false).expect("write");
    store.set_close_to_tray(false).expect("write");
    store.set_notifications(true).expect("write");
    assert!(!store.clipboard_watch().expect("read"));
    assert!(!store.close_to_tray().expect("read"));
    assert!(store.notifications().expect("read"));
}

#[test]
fn the_schedule_defaults_and_round_trips() {
    let store = Store::open_in_memory().expect("open");
    assert_eq!(store.schedule().expect("read"), Schedule::default());

    let schedule = Schedule {
        start_enabled: true,
        start: TimeOfDay::new(22, 15).expect("time"),
        stop_enabled: true,
        stop: TimeOfDay::new(6, 5).expect("time"),
        days: [true, false, true, false, true, false, true],
        on_finish: FinishAction::Quit,
    };
    store.set_schedule(&schedule).expect("write");
    assert_eq!(store.schedule().expect("read"), schedule);

    store.set_schedule(&Schedule::default()).expect("write");
    assert_eq!(store.schedule().expect("read"), Schedule::default());
}

#[test]
fn damaged_schedule_values_fall_back_to_the_defaults() {
    let store = Store::open_in_memory().expect("open");
    store
        .set_setting(SCHEDULE_START_KEY, "soon")
        .expect("write");
    store.set_setting(SCHEDULE_DAYS_KEY, "11").expect("write");
    store
        .set_setting(SCHEDULE_FINISH_KEY, "explode")
        .expect("write");
    assert_eq!(store.schedule().expect("read"), Schedule::default());
}

#[test]
fn the_update_settings_round_trip() {
    let store = Store::open_in_memory().expect("open");
    assert!(store.update_check().expect("read"));
    assert_eq!(store.update_checked_at().expect("read"), None);
    assert_eq!(store.latest_release().expect("read"), None);
    assert_eq!(store.dismissed_update().expect("read"), None);

    store.set_update_check(false).expect("write");
    store.set_update_checked_at(1_700_000_000).expect("write");
    store
        .set_latest_release("1.2.3", "https://example.com/r")
        .expect("write");
    store.set_dismissed_update("1.2.3").expect("write");
    assert!(!store.update_check().expect("read"));
    assert_eq!(
        store.update_checked_at().expect("read"),
        Some(1_700_000_000)
    );
    assert_eq!(
        store.latest_release().expect("read"),
        Some(("1.2.3".to_owned(), "https://example.com/r".to_owned()))
    );
    assert_eq!(
        store.dismissed_update().expect("read").as_deref(),
        Some("1.2.3")
    );
}

#[test]
fn the_theme_and_remote_settings_have_defaults_and_round_trip() {
    let store = Store::open_in_memory().expect("open");
    assert_eq!(store.theme().expect("theme"), Theme::Dark);
    assert!(!store.remote_enabled().expect("flag"));
    assert_eq!(store.remote_port().expect("port"), DEFAULT_REMOTE_PORT);

    store.set_theme(Theme::System).expect("set");
    store.set_remote_enabled(true).expect("set");
    store.set_remote_port(52000).expect("set");
    assert_eq!(store.theme().expect("theme"), Theme::System);
    assert!(store.remote_enabled().expect("flag"));
    assert_eq!(store.remote_port().expect("port"), 52000);

    assert!(store.set_remote_port(80).is_err());
    store.set_setting(THEME_KEY, "pink").expect("damage");
    store.set_setting(REMOTE_PORT_KEY, "x").expect("damage");
    assert_eq!(store.theme().expect("theme"), Theme::Dark);
    assert_eq!(store.remote_port().expect("port"), DEFAULT_REMOTE_PORT);
}

#[test]
fn the_instance_id_and_paired_tokens_round_trip() {
    let store = Store::open_in_memory().expect("open");
    assert_eq!(store.instance_id().expect("read"), None);
    store.set_instance_id("abc").expect("write");
    assert_eq!(store.instance_id().expect("read").as_deref(), Some("abc"));

    assert!(store.paired_tokens().expect("read").is_empty());
    store.add_paired_token("h1").expect("write");
    store.add_paired_token("h2").expect("write");
    assert_eq!(store.paired_tokens().expect("read"), ["h1", "h2"]);
    store.clear_paired_tokens().expect("write");
    assert!(store.paired_tokens().expect("read").is_empty());
}

#[test]
fn the_oldest_pairing_goes_when_the_list_is_full() {
    let store = Store::open_in_memory().expect("open");
    for n in 0..=MAX_PAIRED_BROWSERS {
        store.add_paired_token(&format!("h{n}")).expect("write");
    }
    let hashes = store.paired_tokens().expect("read");
    assert_eq!(hashes.len(), MAX_PAIRED_BROWSERS);
    assert_eq!(hashes[0], "h1");
}
