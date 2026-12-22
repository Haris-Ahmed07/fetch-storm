//! Route handlers of the bridge and the checks on incoming links.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::constants::{ALLOWED_SCHEMES, APP_NAME, MAGNET_PREFIX, MAX_URLS};
use super::types::{AddRequest, AddResponse, BridgeState, ErrorBody, IncomingLinks, PingResponse};

/// Builds a JSON error reply.
pub(super) fn reject(status: StatusCode, message: &str) -> Response {
    let body = ErrorBody {
        error: message.to_owned(),
    };
    (status, Json(body)).into_response()
}

/// Handles `GET /ping`. It needs a token, so the extension can test its pairing with it.
pub(super) async fn ping() -> Json<PingResponse> {
    Json(PingResponse {
        app: APP_NAME,
        version: env!("CARGO_PKG_VERSION"),
    })
}

/// Returns `true` for `http` and `https` links with a host, and for magnet links.
fn is_allowed_url(url: &str) -> bool {
    if url
        .get(..MAGNET_PREFIX.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(MAGNET_PREFIX))
    {
        return true;
    }
    reqwest::Url::parse(url).is_ok_and(|parsed| {
        ALLOWED_SCHEMES.contains(&parsed.scheme()) && parsed.host_str().is_some()
    })
}

/// Handles `POST /add`: validates the links and passes them to the app.
pub(super) async fn add(State(state): State<Arc<BridgeState>>, body: Bytes) -> Response {
    // Validate the body, the link count and every link before anything is passed on.
    let request: AddRequest = match serde_json::from_slice(&body) {
        Ok(request) => request,
        Err(_) => return reject(StatusCode::BAD_REQUEST, "body is not valid JSON"),
    };
    if request.urls.is_empty() {
        return reject(StatusCode::BAD_REQUEST, "no urls given");
    }
    if request.urls.len() > MAX_URLS {
        return reject(StatusCode::BAD_REQUEST, "too many urls");
    }
    if !request.urls.iter().all(|url| is_allowed_url(url)) {
        return reject(
            StatusCode::BAD_REQUEST,
            "only http, https and magnet urls are allowed",
        );
    }
    let accepted = request.urls.len();
    let links = IncomingLinks {
        urls: request.urls,
        referrer: request.referrer,
    };
    if state.links.send(links).await.is_err() {
        return reject(
            StatusCode::SERVICE_UNAVAILABLE,
            "app is not receiving links",
        );
    }
    Json(AddResponse { accepted }).into_response()
}
