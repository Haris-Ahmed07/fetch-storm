//! Store tests: resume.

use super::super::*;
use crate::engine::Segment;
use crate::model::Priority;

use super::sample;

#[test]
fn resume_state_round_trips_and_is_replaced() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("a.zip", Priority::Normal, 1))
        .expect("insert");
    let first = [
        Segment {
            start: 0,
            end: Some(49),
            downloaded: 10,
        },
        Segment {
            start: 50,
            end: None,
            downloaded: 0,
        },
    ];

    store
        .save_resume_state(id, Some("\"v1\""), &first)
        .expect("save");
    let loaded = store.resume_state(id).expect("load");
    assert_eq!(loaded.validator.as_deref(), Some("\"v1\""));
    assert_eq!(loaded.segments, first);

    store
        .save_resume_state(id, None, &first[..1])
        .expect("replace");
    assert_eq!(store.resume_state(id).expect("load").segments.len(), 1);
    assert!(matches!(
        store.resume_state(99),
        Err(StoreError::NotFound(99))
    ));
}

#[test]
fn deleting_a_download_removes_its_segments() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("a.zip", Priority::Normal, 1))
        .expect("insert");
    store
        .save_resume_state(
            id,
            None,
            &[Segment {
                start: 0,
                end: Some(9),
                downloaded: 1,
            }],
        )
        .expect("save");

    store.delete(id).expect("delete");

    let count: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM segments", [], |row| row.get(0))
        .expect("count");
    assert_eq!(count, 0);
}
