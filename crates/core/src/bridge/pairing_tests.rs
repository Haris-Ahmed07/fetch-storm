//! Tests of the token check and of pairing.

use std::time::Duration;

use axum::http::StatusCode;

use super::constants::TOKEN_HEADER;
use super::pairing::hash_token;
use super::tests::{start, start_with_timeout, Harness, EXTENSION_ORIGIN, PAIRED_TOKEN};

const ADD_BODY: &str = r#"{"urls":["https://example.com/a.zip"]}"#;

impl Harness {
    /// Sends `POST /pair` in a task, so the test can answer the request meanwhile.
    fn pair(&self) -> tokio::task::JoinHandle<reqwest::Response> {
        let request = self
            .client
            .post(format!("{}/pair", self.base))
            .header("Origin", EXTENSION_ORIGIN);
        tokio::spawn(async move { request.send().await.unwrap() })
    }
}

#[tokio::test]
async fn hello_needs_no_token() {
    let harness = start().await;
    let response = harness
        .client
        .get(format!("{}/hello", harness.base))
        .header("Origin", EXTENSION_ORIGIN)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let json: serde_json::Value = response.json().await.unwrap();
    assert_eq!(json["app"], "fetchstorm");
    assert_eq!(json["instance"], "test-instance");
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
    harness.shutdown.cancel();
}

#[tokio::test]
async fn hello_still_checks_the_origin() {
    let harness = start().await;
    let response = harness
        .client
        .get(format!("{}/hello", harness.base))
        .header("Origin", "https://evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    harness.shutdown.cancel();
}

#[tokio::test]
async fn add_needs_the_right_token() {
    let mut harness = start().await;
    let missing = harness
        .post_with_token(Some(EXTENSION_ORIGIN), None, ADD_BODY.to_owned())
        .await;
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
    let wrong = harness
        .post_with_token(Some(EXTENSION_ORIGIN), Some("wrong"), ADD_BODY.to_owned())
        .await;
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
    assert!(harness.receiver.try_recv().is_err());

    let right = harness
        .post_with_token(
            Some(EXTENSION_ORIGIN),
            Some(PAIRED_TOKEN),
            ADD_BODY.to_owned(),
        )
        .await;
    assert_eq!(right.status(), StatusCode::OK);
    assert!(harness.receiver.recv().await.is_some());
    harness.shutdown.cancel();
}

#[tokio::test]
async fn ping_needs_a_token_too() {
    let harness = start().await;
    let response = harness
        .client
        .get(format!("{}/ping", harness.base))
        .header("Origin", EXTENSION_ORIGIN)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    harness.shutdown.cancel();
}

#[tokio::test]
async fn allow_gives_a_token_that_works() {
    let mut harness = start().await;
    let pending = harness.pair();
    harness.pair_requests.recv().await.unwrap().answer(true);
    let response = pending.await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let json: serde_json::Value = response.json().await.unwrap();
    let token = json["token"].as_str().unwrap().to_owned();
    assert_eq!(token.len(), 64);

    let saved = harness.store.lock().unwrap().paired_tokens().unwrap();
    assert!(saved.contains(&hash_token(&token)));
    assert!(
        !saved.iter().any(|hash| hash == &token),
        "only the hash is saved"
    );
    let added = harness
        .post_with_token(Some(EXTENSION_ORIGIN), Some(&token), ADD_BODY.to_owned())
        .await;
    assert_eq!(added.status(), StatusCode::OK);
    harness.shutdown.cancel();
}

#[tokio::test]
async fn deny_answers_403_and_saves_nothing() {
    let mut harness = start().await;
    let before = harness.store.lock().unwrap().paired_tokens().unwrap().len();
    let pending = harness.pair();
    harness.pair_requests.recv().await.unwrap().answer(false);
    let response = pending.await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let after = harness.store.lock().unwrap().paired_tokens().unwrap().len();
    assert_eq!(before, after);
    harness.shutdown.cancel();
}

#[tokio::test]
async fn no_answer_in_time_answers_403_and_expires_the_request() {
    let mut harness = start_with_timeout(Duration::from_millis(100)).await;
    let response = harness.pair().await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let request = harness.pair_requests.recv().await.unwrap();
    assert!(request.expired().is_cancelled());
    harness.shutdown.cancel();
}

#[tokio::test]
async fn a_second_pairing_while_one_waits_gets_429() {
    let mut harness = start().await;
    let first = harness.pair();
    let waiting = harness.pair_requests.recv().await.unwrap();
    let second = harness.pair().await.unwrap();
    waiting.answer(false);
    let first = first.await.unwrap();
    assert_eq!(second.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(first.status(), StatusCode::FORBIDDEN);
    harness.shutdown.cancel();
}

#[test]
fn the_token_header_name_is_lower_case() {
    // Header names compare in lower case, so the constant must not hold capitals.
    assert_eq!(TOKEN_HEADER, TOKEN_HEADER.to_ascii_lowercase());
}
