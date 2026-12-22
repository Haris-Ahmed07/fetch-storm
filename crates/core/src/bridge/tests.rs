//! Tests of the bridge against a real local listener.

use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::{header, StatusCode};
use tokio::sync::mpsc::{channel, Receiver};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use super::constants::{
    APP_NAME, MAX_BODY_BYTES, MAX_URLS, PAIR_SLOTS, SEC_FETCH_SITE, TOKEN_HEADER,
};
use super::pairing::hash_token;
use super::server::{bind, bind_first_free, is_from_extension, serve_listener};
use super::types::{BridgeError, BridgeState, IncomingLinks, PairRequest};
use crate::engine::SharedStore;
use crate::store::Store;

pub(super) const EXTENSION_ORIGIN: &str = "chrome-extension://abcdefgh";
/// A token that the harness has already paired.
pub(super) const PAIRED_TOKEN: &str = "a-paired-test-token";

pub(super) struct Harness {
    pub(super) base: String,
    pub(super) receiver: Receiver<IncomingLinks>,
    pub(super) pair_requests: Receiver<PairRequest>,
    pub(super) store: SharedStore,
    pub(super) shutdown: CancellationToken,
    pub(super) client: reqwest::Client,
}

pub(super) async fn start() -> Harness {
    start_with_timeout(Duration::from_secs(5)).await
}

pub(super) async fn start_with_timeout(pair_timeout: Duration) -> Harness {
    let listener = bind(0).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (links, receiver) = channel(8);
    let (pair_sender, pair_requests) = channel(2);
    let store: SharedStore = Arc::new(Mutex::new(Store::open_in_memory().unwrap()));
    store
        .lock()
        .unwrap()
        .add_paired_token(&hash_token(PAIRED_TOKEN))
        .unwrap();
    let state = Arc::new(BridgeState {
        links,
        pair_requests: pair_sender,
        store: store.clone(),
        instance: "test-instance".to_owned(),
        pair_slot: Semaphore::new(PAIR_SLOTS),
        pair_timeout,
    });
    let shutdown = CancellationToken::new();
    tokio::spawn(serve_listener(listener, state, shutdown.clone()));
    Harness {
        base: format!("http://127.0.0.1:{port}"),
        receiver,
        pair_requests,
        store,
        shutdown,
        client: reqwest::Client::new(),
    }
}

impl Harness {
    /// Posts to `/add` with the paired token.
    async fn post(&self, origin: Option<&str>, body: String) -> reqwest::Response {
        self.post_with_token(origin, Some(PAIRED_TOKEN), body).await
    }

    pub(super) async fn post_with_token(
        &self,
        origin: Option<&str>,
        token: Option<&str>,
        body: String,
    ) -> reqwest::Response {
        let mut request = self.client.post(format!("{}/add", self.base)).body(body);
        if let Some(origin) = origin {
            request = request.header("Origin", origin);
        }
        if let Some(token) = token {
            request = request.header(TOKEN_HEADER, token);
        }
        request.send().await.unwrap()
    }
}

fn body_with(urls: &[&str]) -> String {
    serde_json::json!({ "urls": urls, "referrer": "https://example.com/page" }).to_string()
}

#[tokio::test]
async fn accepts_extension_origin() {
    let mut harness = start().await;
    for origin in [EXTENSION_ORIGIN, "moz-extension://1234-abcd"] {
        let response = harness
            .post(
                Some(origin),
                body_with(&["https://example.com/a.zip", "magnet:?xt=urn:btih:abc"]),
            )
            .await;
        assert_eq!(response.status(), StatusCode::OK);
        let links = harness.receiver.recv().await.unwrap();
        assert_eq!(links.urls.len(), 2);
        assert_eq!(links.referrer.as_deref(), Some("https://example.com/page"));
    }
    harness.shutdown.cancel();
}

#[tokio::test]
async fn rejects_web_and_missing_origin() {
    let mut harness = start().await;
    let body = body_with(&["https://example.com/a.zip"]);
    let web = harness
        .post(Some("https://evil.example"), body.clone())
        .await;
    assert_eq!(web.status(), StatusCode::FORBIDDEN);
    let missing = harness.post(None, body).await;
    assert_eq!(missing.status(), StatusCode::FORBIDDEN);
    assert!(harness.receiver.try_recv().is_err());
    harness.shutdown.cancel();
}

#[tokio::test]
async fn rejects_large_body() {
    let harness = start().await;
    let filler = "a".repeat(MAX_BODY_BYTES + 1);
    let response = harness
        .post(Some(EXTENSION_ORIGIN), body_with(&[&filler]))
        .await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    harness.shutdown.cancel();
}

#[tokio::test]
async fn rejects_bad_scheme() {
    let harness = start().await;
    for url in ["file:///etc/passwd", "javascript:alert(1)", "ftp://host/x"] {
        let response = harness
            .post(Some(EXTENSION_ORIGIN), body_with(&[url]))
            .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{url}");
    }
    harness.shutdown.cancel();
}

#[tokio::test]
async fn rejects_too_many_urls() {
    let harness = start().await;
    let urls = vec!["https://example.com/a"; MAX_URLS + 1];
    let response = harness.post(Some(EXTENSION_ORIGIN), body_with(&urls)).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    harness.shutdown.cancel();
}

#[test]
fn chrome_extension_requests_without_origin_are_accepted() {
    let mut headers = header::HeaderMap::new();
    headers.insert(SEC_FETCH_SITE, header::HeaderValue::from_static("none"));
    assert!(is_from_extension(&headers));
}

#[test]
fn web_page_requests_are_refused() {
    let mut cross_site = header::HeaderMap::new();
    cross_site.insert(
        SEC_FETCH_SITE,
        header::HeaderValue::from_static("cross-site"),
    );
    assert!(!is_from_extension(&cross_site));
    let mut web_origin = header::HeaderMap::new();
    web_origin.insert(
        header::ORIGIN,
        header::HeaderValue::from_static("https://evil.example"),
    );
    web_origin.insert(SEC_FETCH_SITE, header::HeaderValue::from_static("none"));
    assert!(!is_from_extension(&web_origin));
    assert!(!is_from_extension(&header::HeaderMap::new()));
}

#[tokio::test]
async fn ping_returns_name_and_version() {
    let harness = start().await;
    let response = harness
        .client
        .get(format!("{}/ping", harness.base))
        .header("Origin", EXTENSION_ORIGIN)
        .header(TOKEN_HEADER, PAIRED_TOKEN)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let json: serde_json::Value = serde_json::from_slice(&response.bytes().await.unwrap()).unwrap();
    assert_eq!(json["app"], APP_NAME);
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
    harness.shutdown.cancel();
}

#[tokio::test]
async fn binds_loopback_only_and_reports_busy_port() {
    let listener = bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    assert_eq!(address.ip(), std::net::IpAddr::V4(Ipv4Addr::LOCALHOST));
    let busy = bind(address.port()).await;
    assert!(matches!(busy, Err(BridgeError::PortBusy { .. })));
}

#[tokio::test]
async fn the_bridge_takes_the_next_free_port() {
    let first = bind(0).await.unwrap();
    let first_port = first.local_addr().unwrap().port();
    // A second port that is free, found by binding and letting go.
    let second_port = bind(0).await.unwrap().local_addr().unwrap().port();

    let bound = bind_first_free(&[first_port, second_port]).await.unwrap();

    assert_eq!(bound.local_addr().unwrap().port(), second_port);
}

#[tokio::test]
async fn a_full_range_is_reported() {
    let first = bind(0).await.unwrap();
    let port = first.local_addr().unwrap().port();
    let result = bind_first_free(&[port]).await;
    assert!(matches!(result, Err(BridgeError::NoFreePort { .. })));
}
