//! Refresh link: swap the address of an unfinished download.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use super::saved::*;
use super::server::*;
use crate::engine::*;
use crate::model::Status;

/// A download of `/slow` that is paused part way, with its row in a store.
struct PausedDownload {
    server: TestServer,
    dir: tempfile::TempDir,
    engine: Engine,
    store: SharedStore,
    id: i64,
    plan: DownloadPlan,
}

async fn paused_download() -> PausedDownload {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::new().expect("engine").with_segment_count(4);
    let probe = engine.probe(&server.url("/slow")).await.expect("probe");
    let plan = engine.prepare(&probe, dir.path()).expect("prepare");
    let store = open_shared_store(&dir.path().join("fetchstorm.db"));
    let id = insert_row(&store, &server, &plan, dir.path());
    pause_midway(&engine, &store, id).await.expect("pause");
    PausedDownload {
        server,
        dir,
        engine,
        store,
        id,
        plan,
    }
}

impl PausedDownload {
    fn saved_bytes(&self) -> u64 {
        let state = lock_store(&self.store)
            .resume_state(self.id)
            .expect("state");
        state.segments.iter().map(|s| s.downloaded).sum()
    }

    async fn refresh(
        &self,
        path: &str,
        stored_total: Option<u64>,
    ) -> Result<Refreshed, EngineError> {
        let validator = lock_store(&self.store)
            .resume_state(self.id)
            .expect("state")
            .validator;
        self.engine
            .refresh_link(&self.server.url(path), stored_total, validator.as_deref())
            .await
    }
}

#[tokio::test]
async fn a_refreshed_link_resumes_the_same_download_to_identical_bytes() {
    let paused = paused_download().await;
    let before = lock_store(&paused.store)
        .resume_state(paused.id)
        .expect("state");
    let saved = paused.saved_bytes();
    assert!(saved > 0 && saved < paused.server.data.len() as u64);

    let refreshed = paused
        .refresh("/slow-moved", paused.plan.total_bytes)
        .await
        .expect("same file");
    assert_eq!(refreshed.warning, None);
    lock_store(&paused.store)
        .update_url(paused.id, refreshed.url.as_str())
        .expect("store the link");

    // The segments are the ones that were saved, so nothing restarts.
    let row = lock_store(&paused.store).list().expect("list").remove(0);
    assert_eq!(row.url, paused.server.url("/slow-moved"));
    let state = lock_store(&paused.store)
        .resume_state(paused.id)
        .expect("state");
    assert_eq!(state, before);
    let plan = DownloadPlan::from_saved(&row, state).expect("plan");
    assert_eq!(plan.url.path(), "/slow-moved");
    assert_eq!(
        plan.segments.iter().map(|s| s.downloaded).sum::<u64>(),
        saved
    );

    let mut job = spawn_job(
        &Handle::current(),
        &Engine::new().expect("engine"),
        Arc::clone(&paused.store),
        paused.id,
        plan,
        CancellationToken::new(),
        crate::bandwidth::Throttle::unlimited(),
    )
    .await
    .expect("spawn job");
    let mut notices = Vec::new();
    while let Some(event) = job.events.recv().await {
        notices.extend(event.notice);
    }
    job.task.await.expect("job task");

    assert!(notices.is_empty(), "the download restarted: {notices:?}");
    assert_eq!(
        lock_store(&paused.store).list().expect("list")[0].status,
        Status::Completed
    );
    assert_file_matches(&paused.plan.final_path, &paused.server.data);
    drop(paused.dir);
}

#[tokio::test]
async fn a_refreshed_link_with_another_size_is_rejected_and_changes_nothing() {
    let paused = paused_download().await;
    let before = lock_store(&paused.store)
        .resume_state(paused.id)
        .expect("state");

    let wrong_size = paused.plan.total_bytes.map(|total| total + 1);
    let result = paused.refresh("/slow-moved", wrong_size).await;

    let error = result.expect_err("size differs");
    assert!(matches!(error, EngineError::DifferentFile(_)));
    let row = lock_store(&paused.store).list().expect("list").remove(0);
    assert_eq!(row.url, paused.server.url("/slow"));
    assert_eq!(
        lock_store(&paused.store)
            .resume_state(paused.id)
            .expect("state"),
        before
    );
}

#[tokio::test]
async fn a_refreshed_link_with_another_validator_is_rejected() {
    let paused = paused_download().await;
    paused.server.state.version.store(2, Ordering::SeqCst);

    let result = paused.refresh("/slow-moved", paused.plan.total_bytes).await;

    assert!(matches!(result, Err(EngineError::DifferentFile(_))));
}

#[tokio::test]
async fn a_refreshed_link_without_a_validator_is_accepted_with_a_warning() {
    let paused = paused_download().await;

    // `/file` has the same bytes and size, but sends no ETag.
    let refreshed = paused
        .refresh("/file", paused.plan.total_bytes)
        .await
        .expect("same size");

    assert_eq!(refreshed.warning, Some(NO_VALIDATOR_WARNING));
}

#[tokio::test]
async fn a_refreshed_link_must_be_http_or_https() {
    let paused = paused_download().await;

    let result = paused
        .engine
        .refresh_link("ftp://example.com/f", paused.plan.total_bytes, None)
        .await;

    assert!(matches!(result, Err(EngineError::UnsupportedScheme(_))));
}
