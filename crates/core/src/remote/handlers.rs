//! Request handlers of the phone remote and the helpers that build its answers.

use std::net::SocketAddr;
use std::time::Instant;

use axum::body::Bytes;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{header, HeaderName, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use serde::de::DeserializeOwned;
use tokio::sync::oneshot;

use super::auth::random_nonce;
use super::constants::{
    GENERIC_FAILURE, LOCKOUT, MAX_URLS, MAX_URL_LEN, NONCE_MARK, PAGE, REPLY_TIMEOUT,
    SESSION_COOKIE, SESSION_TTL,
};
use super::types::{
    AddRequest, ErrorBody, LoginOutcome, LoginRequest, RemoteCommand, RemoteReply, RemoteRequest,
    Shared,
};
use crate::engine::validate_url;

/// Builds a refusal with a JSON error body.
pub(super) fn reject(status: StatusCode, message: &str) -> Response {
    let body = ErrorBody {
        error: message.to_owned(),
    };
    (status, Json(body)).into_response()
}

/// Builds a refusal with the fixed failure text, so no internal detail leaks.
fn generic_failure(status: StatusCode) -> Response {
    reject(status, GENERIC_FAILURE)
}

/// Builds the answer for a body that is not the JSON the route expects.
fn invalid_json() -> Response {
    reject(StatusCode::BAD_REQUEST, "body is not valid JSON")
}

/// Builds the answer for a command that ran.
fn ok_response() -> Response {
    Json(serde_json::json!({ "ok": true })).into_response()
}

/// Reads a JSON request body. The error is the answer to send back.
///
/// # Errors
///
/// Returns the `400` answer to send back when the body is not the expected JSON.
fn parse_json<T: DeserializeOwned>(body: &Bytes) -> Result<T, Response> {
    serde_json::from_slice(body).map_err(|_| invalid_json())
}

/// Serves the phone page with a fresh nonce in its content security policy.
pub(super) async fn page() -> Response {
    let Ok(nonce) = random_nonce() else {
        return generic_failure(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let policy = format!(
        "default-src 'self'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; \
         connect-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'"
    );
    let Ok(policy) = HeaderValue::from_str(&policy) else {
        return generic_failure(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let mut response = Html(PAGE.replace(NONCE_MARK, &nonce)).into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_SECURITY_POLICY, policy);
    response
}

/// Checks the PIN and sets the session cookie when it is right.
pub(super) async fn login(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    State(shared): State<Shared>,
    body: Bytes,
) -> Response {
    let request = match parse_json::<LoginRequest>(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    match shared.auth.login(peer.ip(), &request.pin, Instant::now()) {
        Ok(LoginOutcome::Granted(token)) => granted_response(&token),
        Ok(LoginOutcome::Denied) => reject(StatusCode::UNAUTHORIZED, "wrong PIN"),
        Ok(LoginOutcome::Locked) => locked_response(),
        Err(_) => generic_failure(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

/// Builds the login answer that carries the session cookie.
fn granted_response(token: &str) -> Response {
    // No Secure flag, since the page is plain HTTP on the local network.
    let cookie = format!(
        "{SESSION_COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={}",
        SESSION_TTL.as_secs()
    );
    let mut response = ok_response();
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

/// Builds the lockout answer with a `Retry-After` header.
fn locked_response() -> Response {
    let mut response = reject(
        StatusCode::TOO_MANY_REQUESTS,
        "too many wrong PINs, try again later",
    );
    response.headers_mut().insert(
        HeaderName::from_static("retry-after"),
        HeaderValue::from(LOCKOUT.as_secs()),
    );
    response
}

/// Sends a command to the app and waits for its answer.
///
/// # Errors
///
/// Returns the answer to send back when the app is gone, fails, or is too slow.
async fn ask(shared: &Shared, command: RemoteCommand) -> Result<RemoteReply, Response> {
    let (reply, answer) = oneshot::channel();
    if shared
        .requests
        .send(RemoteRequest { command, reply })
        .await
        .is_err()
    {
        return Err(reject(
            StatusCode::SERVICE_UNAVAILABLE,
            "app is not receiving commands",
        ));
    }
    match tokio::time::timeout(REPLY_TIMEOUT, answer).await {
        Ok(Ok(Ok(reply))) => Ok(reply),
        // The app's own message can name folders, so the phone gets a fixed one.
        Ok(Ok(Err(_)) | Err(_)) => Err(generic_failure(StatusCode::BAD_GATEWAY)),
        Err(_) => Err(reject(StatusCode::GATEWAY_TIMEOUT, "the app took too long")),
    }
}

/// Runs a command that returns nothing and answers `{"ok": true}`.
async fn run_command(shared: &Shared, command: RemoteCommand) -> Response {
    match ask(shared, command).await {
        Ok(_) => ok_response(),
        Err(response) => response,
    }
}

/// Lists every download as JSON rows.
pub(super) async fn list(State(shared): State<Shared>) -> Response {
    match ask(&shared, RemoteCommand::List).await {
        Ok(RemoteReply::Rows(rows)) => {
            Json(serde_json::json!({ "downloads": rows })).into_response()
        }
        Ok(RemoteReply::Done) => generic_failure(StatusCode::BAD_GATEWAY),
        Err(response) => response,
    }
}

/// Applies the same check as for links typed in the app to every link.
///
/// # Errors
///
/// Returns the text of the refusal when the list is empty, too long, or holds a bad link.
fn checked_urls(urls: &[String]) -> Result<Vec<String>, &'static str> {
    if urls.is_empty() {
        return Err("no urls given");
    }
    if urls.len() > MAX_URLS {
        return Err("too many urls");
    }
    urls.iter()
        .map(|url| {
            if url.len() > MAX_URL_LEN {
                return Err("a url is too long");
            }
            validate_url(url)
                .map(|parsed| parsed.to_string())
                .map_err(|_| "only http and https urls are allowed")
        })
        .collect()
}

/// Adds the links of the request after checking each one.
pub(super) async fn add(State(shared): State<Shared>, body: Bytes) -> Response {
    let request = match parse_json::<AddRequest>(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    match checked_urls(&request.urls) {
        Ok(urls) => run_command(&shared, RemoteCommand::Add(urls)).await,
        Err(message) => reject(StatusCode::BAD_REQUEST, message),
    }
}

/// Pauses one download.
pub(super) async fn pause(State(shared): State<Shared>, Path(id): Path<i64>) -> Response {
    run_command(&shared, RemoteCommand::Pause(id)).await
}

/// Resumes one download.
pub(super) async fn resume(State(shared): State<Shared>, Path(id): Path<i64>) -> Response {
    run_command(&shared, RemoteCommand::Resume(id)).await
}

/// Removes one download row.
pub(super) async fn remove(State(shared): State<Shared>, Path(id): Path<i64>) -> Response {
    run_command(&shared, RemoteCommand::Delete(id)).await
}
