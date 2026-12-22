//! Pause and resume, also across a restart of the app.

use std::sync::atomic::Ordering;

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::saved::*;
use super::server::*;
use crate::engine::constants::CHANGED_NOTICE;
use crate::engine::*;
use crate::model::{Download, Engine as EngineKind, Priority, Status};
use crate::store::ResumeState;

#[tokio::test]
async fn pause_and_resume_across_a_restart_gives_identical_bytes() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let db = dir.path().join("fetchstorm.db");
    let engine = Engine::new().expect("engine").with_segment_count(4);
    let probe = engine.probe(&server.url("/slow")).await.expect("probe");
    let plan = engine.prepare(&probe, dir.path()).expect("prepare");
    let store = open_shared_store(&db);
    let id = insert_row(&store, &server, &plan, dir.path());

    pause_midway(&engine, &store, id).await.expect("pause");

    let paused = lock_store(&store).resume_state(id).expect("state");
    let saved: u64 = paused.segments.iter().map(|s| s.downloaded).sum();
    assert!(saved > 0 && saved < server.data.len() as u64);
    assert!(plan.part_path.exists());

    // Simulate a restart: a new store and a new engine on the same database file.
    drop(store);
    let store = open_shared_store(&db);
    let engine = Engine::new().expect("engine");
    assert_eq!(
        lock_store(&store).list().expect("list")[0].status,
        Status::Paused
    );
    run_saved_to_the_end(&engine, &store, id).await;

    assert_eq!(
        lock_store(&store).list().expect("list")[0].status,
        Status::Completed
    );
    assert!(lock_store(&store)
        .resume_state(id)
        .expect("state")
        .segments
        .is_empty());
    assert_file_matches(&plan.final_path, &server.data);
}

#[tokio::test]
async fn a_changed_file_on_resume_restarts_from_zero_with_a_notice() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::new().expect("engine").with_segment_count(4);
    let probe = engine
        .probe(&server.url("/validated"))
        .await
        .expect("probe");
    let mut plan = engine.prepare(&probe, dir.path()).expect("prepare");
    // Old bytes from the first version of the file. They must not survive.
    std::fs::write(
        &plan.part_path,
        vec![0xFF; plan.total_bytes.map_or(0, |t| t as usize)],
    )
    .expect("write part");
    for segment in &mut plan.segments {
        segment.downloaded = 1000;
    }
    server.state.version.store(2, Ordering::SeqCst);
    let (events, mut received) = mpsc::channel(256);

    engine
        .download(plan.clone(), events, CancellationToken::new())
        .await
        .expect("download");

    let mut notices = Vec::new();
    while let Ok(event) = received.try_recv() {
        notices.extend(event.notice);
    }
    assert!(notices.contains(&CHANGED_NOTICE));
    assert_file_matches(&plan.final_path, &server.data);
}

#[test]
fn saved_progress_is_dropped_when_the_part_file_is_gone() {
    let dir = tempfile::tempdir().expect("temp dir");
    let download = Download {
        id: 1,
        url: "http://example.com/a.zip".to_owned(),
        file_name: "a.zip".to_owned(),
        save_dir: dir.path().to_path_buf(),
        total_bytes: Some(100),
        downloaded_bytes: 40,
        status: Status::Paused,
        priority: Priority::Normal,
        engine: EngineKind::Http,
        video: None,
        torrent: None,
        created_at: 1,
        checksum: None,
        checksum_verified: false,
        active_secs: 0,
        error: None,
    };
    let state = ResumeState {
        validator: Some("tag".to_owned()),
        segments: vec![Segment {
            start: 0,
            end: Some(99),
            downloaded: 40,
        }],
    };

    let without_part = DownloadPlan::from_saved(&download, state.clone()).expect("plan");
    assert_eq!(without_part.segments[0].downloaded, 0);

    std::fs::write(dir.path().join("a.zip.part"), b"x").expect("write part");
    let with_part = DownloadPlan::from_saved(&download, state).expect("plan");
    assert_eq!(with_part.segments[0].downloaded, 40);
    assert_eq!(with_part.validator.as_deref(), Some("tag"));
}
