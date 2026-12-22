//! Checksum checks of finished downloads.

use std::sync::{Arc, Mutex};

use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use super::server::*;
use crate::checksum::Checksum;
use crate::engine::*;
use crate::model::{Download, Engine as EngineKind, NewDownload, Priority, Status};
use crate::store::Store;

async fn run_with_checksum(checksum: Option<Checksum>) -> (Download, tempfile::TempDir) {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::new().expect("engine").with_segment_count(4);
    let probe = engine.probe(&server.url("/file")).await.expect("probe");
    let mut plan = engine.prepare(&probe, dir.path()).expect("prepare");
    plan.checksum = checksum.clone();
    let store: SharedStore = Arc::new(Mutex::new(Store::open_in_memory().expect("store")));
    let id = lock_store(&store)
        .insert(&NewDownload {
            url: server.url("/file"),
            file_name: plan.file_name(),
            save_dir: dir.path().to_path_buf(),
            total_bytes: plan.total_bytes,
            priority: Priority::Normal,
            engine: EngineKind::Http,
            video: None,
            torrent: None,
            created_at: 1,
            checksum,
        })
        .expect("insert");
    let mut job = spawn_job(
        &Handle::current(),
        &engine,
        Arc::clone(&store),
        id,
        plan,
        CancellationToken::new(),
        crate::bandwidth::Throttle::unlimited(),
    )
    .await
    .expect("spawn job");
    while job.events.recv().await.is_some() {}
    job.task.await.expect("job task");
    let row = lock_store(&store).list().expect("list").remove(0);
    (row, dir)
}

#[tokio::test]
async fn a_matching_checksum_is_recorded_on_the_completed_row() {
    let data = test_data();
    let wanted = Checksum::parse(&format!("sha256:{}", hex(&digest(&data)))).expect("checksum");

    let (row, _) = run_with_checksum(Some(wanted)).await;

    assert_eq!(row.status, Status::Completed);
    assert!(row.checksum_verified);
    assert!(row.checksum.is_some());
}

#[tokio::test]
async fn a_wrong_checksum_fails_the_row_and_keeps_the_file() {
    let wanted = Checksum::parse(&"0".repeat(32)).expect("checksum");

    let (row, _dir) = run_with_checksum(Some(wanted)).await;

    assert_eq!(row.status, Status::Failed);
    assert_eq!(row.error.as_deref(), Some("Checksum mismatch"));
    assert!(!row.checksum_verified);
    assert!(row.save_dir.join(&row.file_name).is_file());
}

#[tokio::test]
async fn a_download_without_a_checksum_completes_as_before() {
    let (row, _) = run_with_checksum(None).await;

    assert_eq!(row.status, Status::Completed);
    assert!(!row.checksum_verified);
    assert!(row.checksum.is_none());
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
