//! Downloads of whole files: ranges, retries, size checks and name clashes.

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::server::*;
use crate::engine::segments::single_segment;
use crate::engine::*;

#[tokio::test]
async fn multipart_download_matches_the_source() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");

    let (plan, result) = download_to_dir(&server, "/file", dir.path()).await;

    assert_eq!(plan.segments.len(), 4);
    assert_eq!(result.expect("download").bytes, server.data.len() as u64);
    assert_file_matches(&plan.final_path, &server.data);
    assert!(!plan.part_path.exists());
}

#[tokio::test]
async fn server_without_ranges_uses_one_stream() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");

    let (plan, result) = download_to_dir(&server, "/norange", dir.path()).await;

    assert_eq!(plan.segments.len(), 1);
    result.expect("download");
    assert_file_matches(&plan.final_path, &server.data);
}

#[tokio::test]
async fn ignored_range_requests_fall_back_to_one_stream() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");

    let (plan, result) = download_to_dir(&server, "/ignores", dir.path()).await;

    assert_eq!(plan.segments.len(), 4);
    result.expect("download");
    assert_file_matches(&plan.final_path, &server.data);
}

#[tokio::test]
async fn a_failed_request_is_retried() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");

    let (plan, result) = download_to_dir(&server, "/flaky", dir.path()).await;

    result.expect("download after retry");
    assert_file_matches(&plan.final_path, &server.data);
}

#[tokio::test]
async fn a_too_many_requests_reply_is_retried_instead_of_failing() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");

    let (plan, result) = download_to_dir(&server, "/toomany", dir.path()).await;

    result.expect("download after the 429");
    assert_file_matches(&plan.final_path, &server.data);
}

#[tokio::test]
async fn segments_keep_waiting_while_the_server_says_it_is_busy() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");

    let (plan, result) = download_to_dir(&server, "/busy", dir.path()).await;

    result.expect("download once the server has room");
    assert_file_matches(&plan.final_path, &server.data);
}

#[tokio::test]
async fn a_reply_for_the_wrong_range_fails_and_keeps_the_part_file() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");

    let (plan, result) = download_to_dir(&server, "/wrongrange", dir.path()).await;

    assert!(matches!(result, Err(EngineError::InvalidRange(_))));
    assert!(plan.part_path.exists());
    assert!(!plan.final_path.exists());
}

#[tokio::test]
async fn extra_bytes_from_the_server_are_dropped() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");

    let (plan, result) = download_to_dir(&server, "/oversend", dir.path()).await;

    result.expect("download");
    assert_file_matches(&plan.final_path, &server.data);
}

#[tokio::test]
async fn a_stream_that_ends_early_is_a_size_mismatch() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::new().expect("engine");
    let probe = engine.probe(&server.url("/norange")).await.expect("probe");
    let mut plan = engine.prepare(&probe, dir.path()).expect("prepare");
    // Claim more bytes than the server has: the open-ended segment reads to the end.
    let claimed = server.data.len() as u64 + 100;
    plan.total_bytes = Some(claimed);
    plan.segments = vec![single_segment(None)];
    let (events, _received) = mpsc::channel(64);

    let result = engine
        .download(plan.clone(), events, CancellationToken::new())
        .await;

    assert!(matches!(
        result,
        Err(EngineError::SizeMismatch { expected, .. }) if expected == claimed
    ));
    assert!(plan.part_path.exists());
    assert!(!plan.final_path.exists());
}

#[tokio::test]
async fn retries_stop_after_the_budget_is_used() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::new().expect("engine").with_segment_count(1);
    let probe = engine
        .probe(&server.url("/always503"))
        .await
        .expect("probe");
    let plan = engine.prepare(&probe, dir.path()).expect("prepare");
    let (events, _received) = mpsc::channel(64);

    let result = engine
        .download(plan, events, CancellationToken::new())
        .await;

    assert!(matches!(result, Err(EngineError::HttpStatus(503))));
    // One first attempt plus three retries.
    assert_eq!(server.get_requests(), 4);
}

#[tokio::test]
async fn client_errors_are_not_retried() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::new().expect("engine").with_segment_count(1);
    let probe = engine.probe(&server.url("/notfound")).await.expect("probe");
    let plan = engine.prepare(&probe, dir.path()).expect("prepare");
    let (events, _received) = mpsc::channel(64);

    let result = engine
        .download(plan, events, CancellationToken::new())
        .await;

    assert!(matches!(result, Err(EngineError::HttpStatus(404))));
    assert_eq!(server.get_requests(), 1);
}

#[tokio::test]
async fn a_different_total_in_content_range_fails() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");

    let (plan, result) = download_to_dir(&server, "/othertotal", dir.path()).await;

    assert!(matches!(result, Err(EngineError::InvalidRange(_))));
    assert!(plan.part_path.exists());
}

#[tokio::test]
async fn a_full_reply_to_a_resume_restarts_as_one_stream() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::new().expect("engine");
    let probe = engine.probe(&server.url("/ignores")).await.expect("probe");
    let mut plan = engine.prepare(&probe, dir.path()).expect("prepare");
    // Pretend 1000 bytes arrived earlier. The server will not honor the range.
    std::fs::write(&plan.part_path, vec![0xFF; 1000]).expect("write part");
    plan.segments = vec![Segment {
        start: 0,
        end: plan.total_bytes.map(|total| total - 1),
        downloaded: 1000,
    }];
    let (events, _received) = mpsc::channel(64);

    engine
        .download(plan.clone(), events, CancellationToken::new())
        .await
        .expect("download");

    assert_file_matches(&plan.final_path, &server.data);
}

#[tokio::test]
async fn ranged_requests_carry_the_validator() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");

    let (plan, result) = download_to_dir(&server, "/validated", dir.path()).await;

    assert_eq!(plan.validator.as_deref(), Some("\"v1\""));
    result.expect("the server rejects ranged requests without If-Range");
    assert_file_matches(&plan.final_path, &server.data);
}

#[tokio::test]
async fn a_changed_file_fails_and_keeps_the_part_file() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");

    let (plan, result) = download_to_dir(&server, "/changed", dir.path()).await;

    assert!(matches!(result, Err(EngineError::FileChanged)));
    assert!(plan.part_path.exists());
}

#[tokio::test]
async fn an_empty_file_downloads_as_an_empty_file() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");

    let (plan, result) = download_to_dir(&server, "/empty", dir.path()).await;

    assert_eq!(plan.total_bytes, Some(0));
    assert_eq!(result.expect("download").bytes, 0);
    assert_eq!(
        std::fs::read(&plan.final_path).expect("read"),
        Vec::<u8>::new()
    );
}

#[tokio::test]
async fn two_downloads_with_the_same_name_get_different_files() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::new().expect("engine").with_segment_count(4);
    let probe = engine.probe(&server.url("/file")).await.expect("probe");

    let first = engine.prepare(&probe, dir.path()).expect("prepare");
    let second = engine.prepare(&probe, dir.path()).expect("prepare");
    assert_ne!(first.final_path, second.final_path);

    let run = |plan: DownloadPlan| {
        let engine = engine.clone();
        async move {
            let (events, _received) = mpsc::channel(64);
            engine
                .download(plan, events, CancellationToken::new())
                .await
        }
    };
    let (a, b) = tokio::join!(run(first.clone()), run(second.clone()));

    a.expect("first download");
    b.expect("second download");
    assert_file_matches(&first.final_path, &server.data);
    assert_file_matches(&second.final_path, &server.data);
}

#[tokio::test]
async fn a_file_that_appears_during_the_download_is_not_overwritten() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::new().expect("engine").with_segment_count(4);
    let probe = engine.probe(&server.url("/file")).await.expect("probe");
    let plan = engine.prepare(&probe, dir.path()).expect("prepare");
    std::fs::write(&plan.final_path, b"somebody else's file").expect("write other file");
    let (events, _received) = mpsc::channel(64);

    let finished = engine
        .download(plan.clone(), events, CancellationToken::new())
        .await
        .expect("download");

    assert_ne!(finished.final_path, plan.final_path);
    assert_eq!(
        std::fs::read(&plan.final_path).expect("read"),
        b"somebody else's file"
    );
    assert_file_matches(&finished.final_path, &server.data);
}

#[tokio::test]
async fn a_disk_that_is_too_small_fails_before_downloading() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::new().expect("engine");
    let probe = engine.probe(&server.url("/norange")).await.expect("probe");
    let mut plan = engine.prepare(&probe, dir.path()).expect("prepare");
    plan.total_bytes = Some(u64::MAX);
    let (events, _received) = mpsc::channel(64);

    let result = engine
        .download(plan, events, CancellationToken::new())
        .await;

    assert!(matches!(result, Err(EngineError::NotEnoughSpace { .. })));
    assert_eq!(server.get_requests(), 0);
}
