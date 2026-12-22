//! Helpers for tests that keep a download in a store.

use std::path::Path;
use std::sync::{Arc, Mutex};

use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use super::server::*;
use crate::engine::*;
use crate::model::{Engine as EngineKind, NewDownload, Priority, Status};
use crate::store::Store;

pub(super) fn open_shared_store(path: &Path) -> SharedStore {
    Arc::new(Mutex::new(Store::open(path).expect("open store")))
}

pub(super) fn insert_row(
    store: &SharedStore,
    server: &TestServer,
    plan: &DownloadPlan,
    dir: &Path,
) -> i64 {
    let guard = lock_store(store);
    let id = guard
        .insert(&NewDownload {
            url: server.url("/slow"),
            file_name: plan.file_name(),
            save_dir: dir.to_path_buf(),
            total_bytes: plan.total_bytes,
            priority: Priority::Normal,
            engine: EngineKind::Http,
            video: None,
            torrent: None,
            created_at: 1,
            checksum: None,
        })
        .expect("insert");
    guard
        .save_resume_state(id, plan.validator.as_deref(), &plan.segments)
        .expect("save state");
    id
}

/// Start the saved download and pause it once some bytes arrived.
pub(super) async fn pause_midway(
    engine: &Engine,
    store: &SharedStore,
    id: i64,
) -> Result<(), EngineError> {
    let row = lock_store(store).list().expect("list").remove(0);
    let state = lock_store(store).resume_state(id).expect("state");
    let plan = DownloadPlan::from_saved(&row, state)?;
    let cancel = CancellationToken::new();
    let mut job = spawn_job(
        &Handle::current(),
        engine,
        Arc::clone(store),
        id,
        plan,
        cancel.clone(),
        crate::bandwidth::Throttle::unlimited(),
    )
    .await?;
    while let Some(event) = job.events.recv().await {
        if event.downloaded_bytes > 0 {
            break;
        }
    }
    cancel.cancel();
    job.task.await.expect("job task");
    lock_store(store).update_status(id, Status::Paused, None)?;
    Ok(())
}

pub(super) async fn run_saved_to_the_end(engine: &Engine, store: &SharedStore, id: i64) {
    let row = lock_store(store).list().expect("list").remove(0);
    let state = lock_store(store).resume_state(id).expect("state");
    let plan = DownloadPlan::from_saved(&row, state).expect("plan");
    let mut job = spawn_job(
        &Handle::current(),
        engine,
        Arc::clone(store),
        id,
        plan,
        CancellationToken::new(),
        crate::bandwidth::Throttle::unlimited(),
    )
    .await
    .expect("spawn job");
    while job.events.recv().await.is_some() {}
    job.task.await.expect("job task");
}
