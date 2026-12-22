//! Integration tests of the phone remote against a real local server.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::{header, StatusCode};
use tokio::sync::mpsc::channel;

use super::constants::{
    MAX_BODY_BYTES, MAX_FAILURES, MAX_URLS, MAX_URL_LEN, NONCE_MARK, SESSION_COOKIE,
};
use super::{
    is_lan_address, lan_address, RemoteCommand, RemoteReply, RemoteRequest, RemoteRow, RemoteServer,
};

struct Harness {
    server: RemoteServer,
    base: String,
    client: reqwest::Client,
    seen: Arc<Mutex<Vec<RemoteCommand>>>,
}

fn sample_row() -> RemoteRow {
    RemoteRow {
        id: 7,
        name: "a.zip".to_owned(),
        status: "downloading",
        downloaded: 50,
        total: Some(100),
        speed: 10,
    }
}

async fn start() -> Harness {
    let (sender, mut receiver) = channel::<RemoteRequest>(8);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        while let Some(request) = receiver.recv().await {
            let reply = match &request.command {
                RemoteCommand::List => RemoteReply::Rows(vec![sample_row()]),
                other => {
                    log.lock().expect("log").push(other.clone());
                    RemoteReply::Done
                }
            };
            drop(request.reply.send(Ok(reply)));
        }
    });
    let server = RemoteServer::start(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), sender)
        .await
        .expect("start");
    let base = format!("http://127.0.0.1:{}", server.port());
    Harness {
        server,
        base,
        client: reqwest::Client::new(),
        seen,
    }
}

impl Harness {
    async fn login(&self, pin: &str) -> reqwest::Response {
        self.client
            .post(format!("{}/api/login", self.base))
            .body(serde_json::json!({ "pin": pin }).to_string())
            .send()
            .await
            .expect("login")
    }

    /// Log in with the right PIN and give back the cookie header value.
    async fn session(&self) -> String {
        let response = self.login(&self.server.pin()).await;
        assert_eq!(response.status(), StatusCode::OK);
        let cookie = response
            .headers()
            .get(header::SET_COOKIE)
            .expect("cookie")
            .to_str()
            .expect("text")
            .to_owned();
        cookie.split(';').next().expect("pair").to_owned()
    }

    async fn send(
        &self,
        method: reqwest::Method,
        path: &str,
        cookie: Option<&str>,
        body: Option<String>,
    ) -> reqwest::Response {
        let mut request = self.client.request(method, format!("{}{path}", self.base));
        if let Some(cookie) = cookie {
            request = request.header("Cookie", cookie);
        }
        if let Some(body) = body {
            request = request.body(body);
        }
        request.send().await.expect("send")
    }
}

fn wrong_pin(real: &str) -> &'static str {
    if real == "000000" {
        "111111"
    } else {
        "000000"
    }
}

#[tokio::test]
async fn the_api_needs_a_session() {
    let harness = start().await;
    for (method, path) in [
        (reqwest::Method::GET, "/api/downloads"),
        (reqwest::Method::POST, "/api/downloads"),
        (reqwest::Method::POST, "/api/downloads/7/pause"),
        (reqwest::Method::POST, "/api/downloads/7/resume"),
        (reqwest::Method::DELETE, "/api/downloads/7"),
    ] {
        let response = harness.send(method, path, None, None).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
    }
    let forged = format!("{SESSION_COOKIE}={}", "ab".repeat(32));
    let response = harness
        .send(reqwest::Method::GET, "/api/downloads", Some(&forged), None)
        .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(harness.seen.lock().expect("log").is_empty());
}

#[tokio::test]
async fn a_wrong_pin_is_refused_and_sets_no_cookie() {
    let harness = start().await;
    let response = harness.login(wrong_pin(&harness.server.pin())).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(response.headers().get(header::SET_COOKIE).is_none());
}

#[tokio::test]
async fn five_wrong_pins_lock_the_address() {
    let harness = start().await;
    let pin = harness.server.pin();
    for _ in 0..MAX_FAILURES {
        let response = harness.login(wrong_pin(&pin)).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
    let locked = harness.login(&pin).await;
    assert_eq!(locked.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(locked.headers().get(header::SET_COOKIE).is_none());
}

#[tokio::test]
async fn the_cookie_is_http_only_strict_and_32_bytes() {
    let harness = start().await;
    let response = harness.login(&harness.server.pin()).await;
    let cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .expect("cookie")
        .to_str()
        .expect("text")
        .to_owned();
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Strict"));
    let token = cookie
        .strip_prefix("fs_session=")
        .and_then(|rest| rest.split(';').next())
        .expect("token");
    assert_eq!(token.len(), 64);
}

#[tokio::test]
async fn pin_then_list_then_add_then_pause_then_resume_then_delete() {
    let harness = start().await;
    let cookie = harness.session().await;

    let listed = harness
        .send(reqwest::Method::GET, "/api/downloads", Some(&cookie), None)
        .await;
    assert_eq!(listed.status(), StatusCode::OK);
    let json: serde_json::Value = listed.json().await.expect("json");
    assert_eq!(json["downloads"][0]["name"], "a.zip");
    assert_eq!(json["downloads"][0]["status"], "downloading");
    assert!(json["downloads"][0].get("url").is_none());

    let body = serde_json::json!({ "urls": ["https://example.com/a.zip"] }).to_string();
    let added = harness
        .send(
            reqwest::Method::POST,
            "/api/downloads",
            Some(&cookie),
            Some(body),
        )
        .await;
    assert_eq!(added.status(), StatusCode::OK);
    for (method, path) in [
        (reqwest::Method::POST, "/api/downloads/7/pause"),
        (reqwest::Method::POST, "/api/downloads/7/resume"),
        (reqwest::Method::DELETE, "/api/downloads/7"),
    ] {
        let response = harness.send(method, path, Some(&cookie), None).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
    }
    assert_eq!(
        *harness.seen.lock().expect("log"),
        [
            RemoteCommand::Add(vec!["https://example.com/a.zip".to_owned()]),
            RemoteCommand::Pause(7),
            RemoteCommand::Resume(7),
            RemoteCommand::Delete(7),
        ]
    );
}

#[tokio::test]
async fn links_are_checked_before_the_app_sees_them() {
    let harness = start().await;
    let cookie = harness.session().await;
    let too_many = vec!["https://example.com/a"; MAX_URLS + 1];
    let long = format!("https://example.com/{}", "a".repeat(MAX_URL_LEN));
    for urls in [
        vec!["file:///etc/passwd".to_owned()],
        vec!["javascript:alert(1)".to_owned()],
        vec!["magnet:?xt=urn:btih:abc".to_owned()],
        vec!["/etc/passwd".to_owned()],
        vec![
            "https://example.com/ok".to_owned(),
            "ftp://host/x".to_owned(),
        ],
        vec![],
        too_many.iter().map(ToString::to_string).collect(),
        vec![long],
    ] {
        let body = serde_json::json!({ "urls": urls }).to_string();
        let response = harness
            .send(
                reqwest::Method::POST,
                "/api/downloads",
                Some(&cookie),
                Some(body),
            )
            .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
    let response = harness
        .send(
            reqwest::Method::POST,
            "/api/downloads",
            Some(&cookie),
            Some("not json".to_owned()),
        )
        .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(harness.seen.lock().expect("log").is_empty());
}

#[tokio::test]
async fn a_body_over_64_kib_is_refused() {
    let harness = start().await;
    let cookie = harness.session().await;
    let big = "a".repeat(MAX_BODY_BYTES + 1);
    let body = serde_json::json!({ "urls": [format!("https://example.com/{big}")] }).to_string();
    let added = harness
        .send(
            reqwest::Method::POST,
            "/api/downloads",
            Some(&cookie),
            Some(body),
        )
        .await;
    assert_eq!(added.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let login = harness
        .client
        .post(format!("{}/api/login", harness.base))
        .body(serde_json::json!({ "pin": big }).to_string())
        .send()
        .await
        .expect("login");
    assert_eq!(login.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn a_new_pin_ends_the_phone_session() {
    let harness = start().await;
    let cookie = harness.session().await;
    harness.server.new_pin().expect("new pin");
    let response = harness
        .send(reqwest::Method::GET, "/api/downloads", Some(&cookie), None)
        .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn every_answer_carries_the_security_headers() {
    let harness = start().await;
    let cookie = harness.session().await;
    let page = harness.send(reqwest::Method::GET, "/", None, None).await;
    assert_eq!(page.status(), StatusCode::OK);
    let policy = page
        .headers()
        .get(header::CONTENT_SECURITY_POLICY)
        .expect("csp")
        .to_str()
        .expect("text")
        .to_owned();
    assert!(policy.starts_with("default-src 'self'"));
    let html = page.text().await.expect("html");
    let nonce = policy
        .split("script-src 'nonce-")
        .nth(1)
        .and_then(|rest| rest.split('\'').next())
        .expect("nonce");
    assert!(html.contains(&format!("<script nonce=\"{nonce}\">")));
    assert!(!html.contains(NONCE_MARK));
    assert!(!html.contains("http://") && !html.contains("https://"));

    let api = harness
        .send(reqwest::Method::GET, "/api/downloads", Some(&cookie), None)
        .await;
    let missing = harness
        .send(reqwest::Method::GET, "/nope", None, None)
        .await;
    for response in [page_headers_check(&api), page_headers_check(&missing)] {
        assert!(response);
    }
}

fn page_headers_check(response: &reqwest::Response) -> bool {
    let headers = response.headers();
    headers.get("x-frame-options").is_some_and(|v| v == "DENY")
        && headers
            .get("referrer-policy")
            .is_some_and(|v| v == "no-referrer")
        && headers
            .get("cache-control")
            .is_some_and(|v| v == "no-store")
        && headers.contains_key("content-security-policy")
}

#[tokio::test]
async fn the_port_closes_when_the_server_is_dropped() {
    let harness = start().await;
    let base = harness.base.clone();
    drop(harness);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let result = reqwest::Client::new().get(&base).send().await;
    assert!(result.is_err());
}

#[test]
fn the_lan_address_is_private_when_found() {
    if let Some(ip) = lan_address() {
        assert!(is_lan_address(IpAddr::V4(ip)));
        assert!(!ip.is_loopback());
    }
}
