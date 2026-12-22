//! Store tests: downloads.

use rusqlite::params;

use super::super::*;
use crate::checksum::Checksum;
use crate::engine::Segment;
use crate::model::{Priority, Status, QUEUE_PAUSE_NOTE};

use super::sample;

#[test]
fn insert_then_list_returns_the_download() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("a.zip", Priority::Normal, 10))
        .expect("insert");

    let items = store.list().expect("list");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, id);
    assert_eq!(items[0].status, Status::Queued);
    assert_eq!(items[0].total_bytes, Some(1000));
    assert_eq!(items[0].downloaded_bytes, 0);
}

#[test]
fn list_orders_by_priority_then_age() {
    let store = Store::open_in_memory().expect("open");
    store
        .insert(&sample("low", Priority::Low, 1))
        .expect("insert");
    store
        .insert(&sample("normal-new", Priority::Normal, 3))
        .expect("insert");
    store
        .insert(&sample("high", Priority::High, 4))
        .expect("insert");
    store
        .insert(&sample("normal-old", Priority::Normal, 2))
        .expect("insert");

    let names: Vec<String> = store
        .list()
        .expect("list")
        .into_iter()
        .map(|d| d.file_name)
        .collect();
    assert_eq!(names, ["high", "normal-old", "normal-new", "low"]);
}

#[test]
fn update_status_stores_error_text() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("a.zip", Priority::Normal, 1))
        .expect("insert");

    store
        .update_status(id, Status::Failed, Some("connection reset"))
        .expect("update");

    let item = &store.list().expect("list")[0];
    assert_eq!(item.status, Status::Failed);
    assert_eq!(item.error.as_deref(), Some("connection reset"));
}

#[test]
fn update_progress_stores_bytes() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("a.zip", Priority::Normal, 1))
        .expect("insert");

    store.update_progress(id, 400, Some(2000)).expect("update");

    let item = &store.list().expect("list")[0];
    assert_eq!(item.downloaded_bytes, 400);
    assert_eq!(item.total_bytes, Some(2000));
}

#[test]
fn delete_removes_the_row() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("a.zip", Priority::Normal, 1))
        .expect("insert");

    store.delete(id).expect("delete");

    assert!(store.list().expect("list").is_empty());
}

#[test]
fn unknown_id_is_reported() {
    let store = Store::open_in_memory().expect("open");
    assert!(matches!(store.delete(99), Err(StoreError::NotFound(99))));
    assert!(matches!(
        store.update_status(99, Status::Paused, None),
        Err(StoreError::NotFound(99))
    ));
}

#[test]
fn invalid_stored_status_is_reported() {
    let store = Store::open_in_memory().expect("open");
    store
        .insert(&sample("a.zip", Priority::Normal, 1))
        .expect("insert");
    store
        .conn
        .execute("UPDATE downloads SET status = 'bogus'", [])
        .expect("corrupt row");

    assert!(matches!(
        store.list(),
        Err(StoreError::InvalidValue {
            column: "status",
            ..
        })
    ));
}

#[test]
fn huge_byte_counts_saturate_instead_of_failing() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("a.zip", Priority::Normal, 1))
        .expect("insert");

    store
        .update_progress(id, u64::MAX, Some(u64::MAX))
        .expect("update");

    let item = &store.list().expect("list")[0];
    let max = i64::MAX.unsigned_abs();
    assert_eq!(item.downloaded_bytes, max);
    assert_eq!(item.total_bytes, Some(max));
}

#[test]
fn interrupted_downloads_become_paused() {
    let store = Store::open_in_memory().expect("open");
    let running = store
        .insert(&sample("a", Priority::Normal, 1))
        .expect("insert");
    let queued = store
        .insert(&sample("b", Priority::Normal, 2))
        .expect("insert");
    store
        .update_status(running, Status::Downloading, None)
        .expect("update");

    assert_eq!(store.reset_interrupted().expect("reset"), 1);

    let items = store.list().expect("list");
    let status_of = |id| items.iter().find(|d| d.id == id).map(|d| d.status);
    assert_eq!(status_of(running), Some(Status::Paused));
    assert_eq!(status_of(queued), Some(Status::Queued));
}

#[test]
fn update_file_name_changes_the_name() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("a.zip", Priority::Normal, 1))
        .expect("insert");

    store.update_file_name(id, "a (1).zip").expect("rename");

    assert_eq!(store.list().expect("list")[0].file_name, "a (1).zip");
    assert!(matches!(
        store.update_file_name(99, "x"),
        Err(StoreError::NotFound(99))
    ));
}

#[test]
fn priority_change_reorders_the_list() {
    let store = Store::open_in_memory().expect("open");
    store
        .insert(&sample("first", Priority::Normal, 1))
        .expect("insert");
    let second = store
        .insert(&sample("second", Priority::Normal, 2))
        .expect("insert");

    store.set_priority(second, Priority::High).expect("set");

    let names: Vec<String> = store
        .list()
        .expect("list")
        .into_iter()
        .map(|d| d.file_name)
        .collect();
    assert_eq!(names, ["second", "first"]);
}

#[test]
fn a_pause_by_hand_and_a_restart_clear_the_queue_pause_note() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("a", Priority::Normal, 1))
        .expect("insert");
    let note = || store.list().expect("list")[0].error.clone();

    store
        .update_status(id, Status::Paused, Some(QUEUE_PAUSE_NOTE))
        .expect("queue pause");
    assert_eq!(note().as_deref(), Some(QUEUE_PAUSE_NOTE));
    store.pause(id).expect("pause by hand");
    assert_eq!(note(), None);

    store
        .update_status(id, Status::Paused, Some(QUEUE_PAUSE_NOTE))
        .expect("queue pause");
    store.reset_interrupted().expect("restart");
    assert_eq!(note(), None);
}

#[test]
fn pause_and_requeue_only_touch_fitting_states() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("a", Priority::Normal, 1))
        .expect("insert");
    let status = |store: &Store| store.list().expect("list")[0].status;

    store.pause(id).expect("pause");
    assert_eq!(status(&store), Status::Paused);
    store.requeue(id).expect("requeue");
    assert_eq!(status(&store), Status::Queued);

    store
        .update_status(id, Status::Completed, None)
        .expect("update");
    store.pause(id).expect("pause");
    store.requeue(id).expect("requeue");
    assert_eq!(status(&store), Status::Completed);

    store
        .update_status(id, Status::Failed, Some("boom"))
        .expect("update");
    store.requeue(id).expect("requeue");
    let row = &store.list().expect("list")[0];
    assert_eq!((row.status, row.error.as_deref()), (Status::Queued, None));
}

#[test]
fn a_checksum_round_trips_and_can_be_marked_verified() {
    let store = Store::open_in_memory().expect("open");
    let mut new = sample("c", Priority::Normal, 1);
    let checksum = Checksum::parse(&"ab".repeat(16)).expect("checksum");
    new.checksum = Some(checksum.clone());
    let id = store.insert(&new).expect("insert");

    let row = store.list().expect("list").remove(0);
    assert_eq!(row.checksum, Some(checksum));
    assert!(!row.checksum_verified);

    store.set_checksum_verified(id).expect("verified");
    assert!(store.list().expect("list")[0].checksum_verified);
    assert!(matches!(
        store.set_checksum_verified(id + 1),
        Err(StoreError::NotFound(_))
    ));
}

#[test]
fn a_damaged_stored_checksum_is_reported() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("c", Priority::Normal, 1))
        .expect("insert");
    store
        .conn
        .execute(
            "UPDATE downloads SET checksum = 'nonsense' WHERE id = ?1",
            params![id],
        )
        .expect("damage");

    assert!(matches!(
        store.list(),
        Err(StoreError::InvalidValue {
            column: "checksum",
            ..
        })
    ));
}

#[test]
fn update_url_changes_only_the_link_and_keeps_the_segments() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("u", Priority::Normal, 1))
        .expect("insert");
    let segments = [Segment {
        start: 0,
        end: Some(99),
        downloaded: 40,
    }];
    store
        .save_resume_state(id, Some("\"v1\""), &segments)
        .expect("save");

    store
        .update_url(id, "https://new.example/u")
        .expect("update");

    assert_eq!(store.list().expect("list")[0].url, "https://new.example/u");
    let state = store.resume_state(id).expect("state");
    assert_eq!(state.segments, segments);
    assert_eq!(state.validator.as_deref(), Some("\"v1\""));
    assert!(matches!(
        store.update_url(id + 1, "https://x"),
        Err(StoreError::NotFound(_))
    ));
}
