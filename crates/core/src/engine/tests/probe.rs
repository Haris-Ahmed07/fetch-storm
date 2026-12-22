//! Probing links: name, size, range support, redirects and link checks.

use super::server::*;
use crate::engine::*;

#[tokio::test]
async fn probe_reads_name_size_and_range_support() {
    let server = start_server().await;
    let engine = Engine::new().expect("engine");

    let plain = engine.probe(&server.url("/file")).await.expect("probe");
    assert_eq!(plain.file_name, "file");
    assert_eq!(plain.total_bytes, Some(server.data.len() as u64));
    assert!(plain.accepts_ranges);

    let encoded = engine
        .probe(&server.url("/files/my%20video.mp4"))
        .await
        .expect("probe");
    assert_eq!(encoded.file_name, "my video.mp4");

    let attachment = engine
        .probe(&server.url("/attachment"))
        .await
        .expect("probe");
    assert_eq!(attachment.file_name, "report final.pdf");

    let no_range = engine.probe(&server.url("/norange")).await.expect("probe");
    assert!(!no_range.accepts_ranges);
}

#[tokio::test]
async fn probe_falls_back_to_a_ranged_get() {
    let server = start_server().await;
    let engine = Engine::new().expect("engine");

    let found = engine.probe(&server.url("/nohead")).await.expect("probe");

    assert_eq!(found.total_bytes, Some(server.data.len() as u64));
    assert!(found.accepts_ranges);
}

#[tokio::test]
async fn a_zero_length_head_reply_is_checked_with_a_ranged_get() {
    let server = start_server().await;
    let engine = Engine::new().expect("engine");

    let found = engine.probe(&server.url("/zerohead")).await.expect("probe");

    assert_eq!(found.total_bytes, Some(server.data.len() as u64));
}

#[tokio::test]
async fn probe_follows_redirects() {
    let server = start_server().await;
    let engine = Engine::new().expect("engine");

    let found = engine.probe(&server.url("/redirect")).await.expect("probe");

    assert_eq!(found.final_url.path(), "/file");
    assert_eq!(found.file_name, "file");
}

#[tokio::test]
async fn probe_reports_http_errors() {
    let server = start_server().await;
    let engine = Engine::new().expect("engine");

    let result = engine.probe(&server.url("/missing")).await;

    assert!(matches!(result, Err(EngineError::HttpStatus(404))));
}

#[test]
fn only_http_and_https_links_are_accepted() {
    assert!(validate_url("http://example.com/a").is_ok());
    assert!(validate_url("  https://example.com/a  ").is_ok());
    assert!(matches!(
        validate_url("ftp://example.com/a"),
        Err(EngineError::UnsupportedScheme(scheme)) if scheme == "ftp"
    ));
    assert!(matches!(
        validate_url("file:///etc/passwd"),
        Err(EngineError::UnsupportedScheme(_))
    ));
    assert!(matches!(
        validate_url("not a link"),
        Err(EngineError::InvalidUrl(_))
    ));
    assert!(matches!(validate_url(""), Err(EngineError::InvalidUrl(_))));
}

#[test]
fn segment_count_is_clamped() {
    let engine = Engine::new().expect("engine");
    assert_eq!(
        engine.clone().with_segment_count(0).segment_count,
        MIN_SEGMENTS
    );
    assert_eq!(engine.with_segment_count(99).segment_count, MAX_SEGMENTS);
}

#[tokio::test]
async fn endless_redirects_fail_the_probe() {
    let server = start_server().await;
    let engine = Engine::new().expect("engine");

    let result = engine.probe(&server.url("/loop")).await;

    assert!(matches!(result, Err(EngineError::Network(_))));
}
