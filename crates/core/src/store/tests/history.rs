//! Store tests: history.

use rusqlite::params;

use super::super::*;
use crate::model::{Priority, Status};

use super::sample;

#[test]
fn completing_a_download_stamps_the_finish_time_and_history_lists_newest_first() {
    let store = Store::open_in_memory().expect("open");
    let first = store
        .insert(&sample("first", Priority::Normal, 1))
        .expect("insert");
    let second = store
        .insert(&sample("second", Priority::Normal, 2))
        .expect("insert");
    let open = store
        .insert(&sample("open", Priority::Normal, 3))
        .expect("insert");
    assert!(store.history().expect("history").is_empty());

    store
        .update_status(first, Status::Completed, None)
        .expect("complete");
    store
        .conn
        .execute(
            "UPDATE downloads SET finished_at = 10 WHERE id = ?1",
            params![first],
        )
        .expect("backdate");
    store
        .update_status(second, Status::Completed, None)
        .expect("complete");
    store
        .update_status(open, Status::Downloading, None)
        .expect("start");

    let history = store.history().expect("history");
    let names: Vec<&str> = history
        .iter()
        .map(|e| e.download.file_name.as_str())
        .collect();
    assert_eq!(names, ["second", "first"]);
    assert!(history[0].finished_at > 10);
}
