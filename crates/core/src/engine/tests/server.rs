//! A local HTTP server with many behaviors, shared by the engine tests. No real internet is used.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::header::{
    ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_RANGE, ETAG, IF_RANGE, LOCATION, RANGE,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::engine::*;

/// With 4 segments, every segment sees about four of these in a row.
pub(super) const BUSY_REPLIES: usize = 16;
pub(super) const DATA_LEN: usize = 3 * 1024 * 1024 + 13;

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Ranged,
    NoRange,
    /// Advertises ranges but always answers 200.
    IgnoresRange,
    /// The first GET fails with 503.
    Flaky,
    /// The first GET is told to come back later, like a server that limits connections.
    TooManyRequests,
    /// Many GETs in a row are told to come back later, more than one retry budget.
    Busy,
    /// HEAD is refused, so the probe must use a ranged GET.
    NoHead,
    ZeroHead,
    Attachment,
    /// Answers 206 but for the wrong start byte.
    WrongRange,
    /// Answers 206 with the right range but a different file size.
    OtherTotal,
    /// Sends extra bytes after the requested range.
    Oversend,
    /// Every GET fails with 503.
    Always503,
    /// Every GET fails with 404.
    NotFoundGet,
    /// Needs `If-Range: "v1"` on ranged requests.
    Validated,
    /// `HEAD` says `ETag` v1, but `GET` sends a full 200 reply with `ETag` v2.
    Changed,
    /// HEAD is refused and a ranged GET gets 416, like an empty file.
    Empty,
    /// Honors ranges but sends the body slowly, so a test can pause mid-way.
    Slow,
}

pub(super) struct ServerState {
    pub(super) data: Vec<u8>,
    pub(super) gets: AtomicUsize,
    /// The `ETag` is `"v<version>"`. A test bumps it to simulate a changed file.
    pub(super) version: AtomicUsize,
}

pub(super) fn test_data() -> Vec<u8> {
    (0..DATA_LEN)
        .map(|i| (i.wrapping_mul(31) ^ (i >> 8)) as u8)
        .collect()
}

pub(super) fn parse_range(headers: &HeaderMap, len: usize) -> Option<(usize, usize)> {
    let value = headers.get(RANGE)?.to_str().ok()?.strip_prefix("bytes=")?;
    let (start, end) = value.split_once('-')?;
    let start: usize = start.parse().ok()?;
    let end = end.parse().unwrap_or(len - 1).min(len - 1);
    Some((start, end))
}

/// Replies that skip the normal body logic.
pub(super) fn early_reply(
    state: &ServerState,
    mode: Mode,
    method: &Method,
    headers: &HeaderMap,
) -> Option<Response> {
    let is_get = method == Method::GET;
    let status = match mode {
        Mode::NoHead | Mode::Empty if method == Method::HEAD => StatusCode::METHOD_NOT_ALLOWED,
        Mode::ZeroHead if method == Method::HEAD => {
            return Some(
                (StatusCode::OK, [(axum::http::header::CONTENT_LENGTH, "0")]).into_response(),
            );
        }
        Mode::Empty if headers.contains_key(RANGE) => StatusCode::RANGE_NOT_SATISFIABLE,
        Mode::Empty => return Some((StatusCode::OK, Vec::<u8>::new()).into_response()),
        Mode::Flaky if is_get && state.gets.fetch_add(1, Ordering::SeqCst) == 0 => {
            StatusCode::SERVICE_UNAVAILABLE
        }
        Mode::TooManyRequests if is_get && state.gets.fetch_add(1, Ordering::SeqCst) == 0 => {
            StatusCode::TOO_MANY_REQUESTS
        }
        Mode::Busy if is_get && state.gets.fetch_add(1, Ordering::SeqCst) < BUSY_REPLIES => {
            StatusCode::TOO_MANY_REQUESTS
        }
        Mode::Always503 if is_get => {
            state.gets.fetch_add(1, Ordering::SeqCst);
            StatusCode::SERVICE_UNAVAILABLE
        }
        Mode::NotFoundGet if is_get => {
            state.gets.fetch_add(1, Ordering::SeqCst);
            StatusCode::NOT_FOUND
        }
        Mode::Validated if headers.contains_key(RANGE) && !headers.contains_key(IF_RANGE) => {
            StatusCode::BAD_REQUEST
        }
        _ => return None,
    };
    Some(status.into_response())
}

pub(super) fn partial_reply(state: &ServerState, mode: Mode, start: usize, end: usize) -> Response {
    let len = state.data.len();
    let mut body = state.data[start..=end].to_vec();
    if matches!(mode, Mode::Oversend) {
        body.extend_from_slice(b"JUNKJUNKJUNK");
    }
    let claimed_start = if matches!(mode, Mode::WrongRange) {
        start + 1
    } else {
        start
    };
    let claimed_total = if matches!(mode, Mode::OtherTotal) {
        len + 1
    } else {
        len
    };
    let mut response = (StatusCode::PARTIAL_CONTENT, body).into_response();
    let value = format!("bytes {claimed_start}-{end}/{claimed_total}");
    response.headers_mut().insert(
        CONTENT_RANGE,
        HeaderValue::from_str(&value).expect("ascii header"),
    );
    response
}

/// A 206 reply that sends 64 KiB every 20 ms.
pub(super) fn slow_reply(state: &ServerState, start: usize, end: usize) -> Response {
    const CHUNK: usize = 64 * 1024;
    let body = Bytes::copy_from_slice(&state.data[start..=end]);
    let stream = futures_util::stream::unfold(0usize, move |offset| {
        let body = body.clone();
        async move {
            if offset >= body.len() {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
            let next = (offset + CHUNK).min(body.len());
            Some((
                Ok::<_, std::convert::Infallible>(body.slice(offset..next)),
                next,
            ))
        }
    });
    let mut response = (StatusCode::PARTIAL_CONTENT, Body::from_stream(stream)).into_response();
    let value = format!("bytes {start}-{end}/{}", state.data.len());
    response.headers_mut().insert(
        CONTENT_RANGE,
        HeaderValue::from_str(&value).expect("ascii header"),
    );
    response
}

pub(super) fn serve(
    state: &ServerState,
    mode: Mode,
    method: &Method,
    headers: &HeaderMap,
) -> Response {
    if let Some(reply) = early_reply(state, mode, method, headers) {
        return reply;
    }
    let len = state.data.len();
    let etag = format!("\"v{}\"", state.version.load(Ordering::SeqCst));
    let if_range_matches = headers
        .get(IF_RANGE)
        .is_none_or(|value| value.as_bytes() == etag.as_bytes());
    let honors_range =
        !matches!(mode, Mode::NoRange | Mode::IgnoresRange | Mode::Changed) && if_range_matches;
    let range = honors_range.then(|| parse_range(headers, len)).flatten();

    let mut response = match range {
        Some((start, end)) if matches!(mode, Mode::Slow) && method == Method::GET => {
            slow_reply(state, start, end)
        }
        Some((start, end)) => partial_reply(state, mode, start, end),
        None => (StatusCode::OK, state.data.clone()).into_response(),
    };
    let headers = response.headers_mut();
    if !matches!(mode, Mode::NoRange) {
        headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    }
    match mode {
        Mode::Attachment => {
            headers.insert(
                CONTENT_DISPOSITION,
                HeaderValue::from_static("attachment; filename=\"report final.pdf\""),
            );
        }
        Mode::Validated | Mode::Slow => {
            headers.insert(ETAG, HeaderValue::from_str(&etag).expect("ascii header"));
        }
        Mode::Changed => {
            let tag = if method == Method::HEAD {
                "\"v1\""
            } else {
                "\"v2\""
            };
            headers.insert(ETAG, HeaderValue::from_static(tag));
        }
        _ => {}
    }
    response
}

pub(super) const PAGE_HTML: &str = r#"<html><body>
    <a href="/files/one.zip">one</a>
    <a href="two.zip">two</a>
    <a href="ftp://example.com/three.zip">three</a>
    <img src="http://other.example/four.png">
</body></html>"#;

pub(super) async fn page_reply() -> Response {
    ([(axum::http::header::CONTENT_TYPE, "text/html")], PAGE_HTML).into_response()
}

pub(super) async fn big_page_reply() -> Response {
    let body = vec![b'a'; MAX_PAGE_BYTES + 1];
    ([(axum::http::header::CONTENT_TYPE, "text/html")], body).into_response()
}

pub(super) async fn ftp_redirect() -> Response {
    (
        StatusCode::FOUND,
        [(LOCATION, "ftp://example.com/file.zip")],
    )
        .into_response()
}

pub(super) async fn page_redirect() -> Response {
    (StatusCode::FOUND, [(LOCATION, "/files/sub/page")]).into_response()
}

macro_rules! route {
    ($mode:expr) => {
        get(
            |State(state): State<Arc<ServerState>>, method: Method, headers: HeaderMap| async move {
                serve(&state, $mode, &method, &headers)
            },
        )
    };
}

pub(super) struct TestServer {
    pub(super) addr: SocketAddr,
    pub(super) data: Vec<u8>,
    pub(super) state: Arc<ServerState>,
}

impl TestServer {
    pub(super) fn get_requests(&self) -> usize {
        self.state.gets.load(Ordering::SeqCst)
    }

    pub(super) fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }
}

pub(super) async fn start_server() -> TestServer {
    let data = test_data();
    let state = Arc::new(ServerState {
        data: data.clone(),
        gets: AtomicUsize::new(0),
        version: AtomicUsize::new(1),
    });
    let app = Router::new()
        .route("/file", route!(Mode::Ranged))
        .route("/files/{name}", route!(Mode::Ranged))
        .route("/files/sub/page", get(page_reply))
        .route("/norange", route!(Mode::NoRange))
        .route("/ignores", route!(Mode::IgnoresRange))
        .route("/flaky", route!(Mode::Flaky))
        .route("/toomany", route!(Mode::TooManyRequests))
        .route("/busy", route!(Mode::Busy))
        .route("/nohead", route!(Mode::NoHead))
        .route("/zerohead", route!(Mode::ZeroHead))
        .route("/attachment", route!(Mode::Attachment))
        .route("/wrongrange", route!(Mode::WrongRange))
        .route("/othertotal", route!(Mode::OtherTotal))
        .route("/oversend", route!(Mode::Oversend))
        .route("/always503", route!(Mode::Always503))
        .route("/notfound", route!(Mode::NotFoundGet))
        .route("/validated", route!(Mode::Validated))
        .route("/changed", route!(Mode::Changed))
        .route("/empty", route!(Mode::Empty))
        .route("/slow", route!(Mode::Slow))
        .route("/slow-moved", route!(Mode::Slow))
        .route("/page", get(page_reply))
        .route("/bigpage", get(big_page_reply))
        .route("/page-redirect-ftp", get(ftp_redirect))
        .route("/page-redirect", get(page_redirect))
        .route(
            "/loop",
            get(|| async { (StatusCode::FOUND, [(LOCATION, "/loop")]) }),
        )
        .route(
            "/redirect",
            get(|| async { (StatusCode::FOUND, [(LOCATION, "/file")]) }),
        )
        .with_state(Arc::clone(&state));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve");
    });
    TestServer { addr, data, state }
}

pub(super) fn digest(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes).to_vec()
}

pub(super) async fn download_to_dir(
    server: &TestServer,
    path: &str,
    dir: &Path,
) -> (DownloadPlan, Result<Finished, EngineError>) {
    let engine = Engine::new().expect("engine").with_segment_count(4);
    let probe = engine.probe(&server.url(path)).await.expect("probe");
    let plan = engine.prepare(&probe, dir).expect("prepare");
    let (events, mut received) = mpsc::channel(64);
    tokio::spawn(async move { while received.recv().await.is_some() {} });
    let result = engine
        .download(plan.clone(), events, CancellationToken::new())
        .await;
    (plan, result)
}

pub(super) fn assert_file_matches(path: &Path, expected: &[u8]) {
    let actual = std::fs::read(path).expect("read downloaded file");
    assert_eq!(actual.len(), expected.len());
    assert_eq!(digest(&actual), digest(expected));
}
