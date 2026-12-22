//! Store tests: connection.

use super::super::*;
use crate::model::Priority;

use super::sample;

#[test]
fn open_creates_file_and_keeps_data_between_opens() {
    let dir = std::env::temp_dir().join(format!("fetchstorm-store-{}", std::process::id()));
    let path = dir.join("nested").join("fetchstorm.db");

    Store::open(&path)
        .expect("first open")
        .insert(&sample("a.zip", Priority::High, 1))
        .expect("insert");
    let items = Store::open(&path)
        .expect("second open")
        .list()
        .expect("list");
    assert_eq!(items.len(), 1);

    std::fs::remove_dir_all(&dir).expect("clean up");
}
