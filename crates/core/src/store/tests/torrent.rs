//! Store tests: torrent.

use rusqlite::params;

use super::super::*;
use crate::model::{Priority, TorrentRef};

use super::{sample, torrent_row};

#[test]
fn torrent_rows_round_trip_without_loading_the_bytes_into_the_list() {
    let store = Store::open_in_memory().expect("open");
    let id = store.insert(&torrent_row("t")).expect("insert");
    store
        .insert(&sample("plain", Priority::Low, 2))
        .expect("insert");

    let rows = store.list().expect("list");

    assert_eq!(
        rows[0].torrent,
        Some(TorrentRef {
            info_hash: "abc123".to_owned(),
            files: vec![0, 2, 5],
        })
    );
    assert_eq!(rows[1].torrent, None);
    assert_eq!(store.torrent_bytes(id).expect("bytes"), [0, 1, 2, 255]);
}

#[test]
fn torrent_bytes_are_missing_for_other_rows_and_unknown_ids() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("plain", Priority::Normal, 1))
        .expect("insert");

    assert!(matches!(
        store.torrent_bytes(id),
        Err(StoreError::InvalidValue {
            column: "torrent_bytes",
            ..
        })
    ));
    assert!(matches!(
        store.torrent_bytes(99),
        Err(StoreError::NotFound(99))
    ));
}

#[test]
fn invalid_stored_torrent_files_are_reported() {
    let store = Store::open_in_memory().expect("open");
    let id = store.insert(&torrent_row("t")).expect("insert");
    store
        .conn
        .execute(
            "UPDATE downloads SET torrent_files = 'x,y' WHERE id = ?1",
            params![id],
        )
        .expect("corrupt");

    assert!(matches!(
        store.list(),
        Err(StoreError::InvalidValue {
            column: "torrent_files",
            ..
        })
    ));
}

#[test]
fn deleting_a_torrent_row_removes_its_bytes() {
    let store = Store::open_in_memory().expect("open");
    let id = store.insert(&torrent_row("t")).expect("insert");

    store.delete(id).expect("delete");

    assert!(matches!(
        store.torrent_bytes(id),
        Err(StoreError::NotFound(_))
    ));
}
