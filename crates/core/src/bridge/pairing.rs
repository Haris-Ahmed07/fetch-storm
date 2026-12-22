//! Pairing: the install id, the token check and the `/hello` and `/pair` routes.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use sha2::{Digest, Sha256};
use subtle::{Choice, ConstantTimeEq};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use super::constants::{APP_NAME, INSTANCE_BYTES, MAX_TOKEN_LEN, TOKEN_BYTES, TOKEN_HEADER};
use super::handlers::reject;
use super::types::{BridgeError, BridgeState, HelloResponse, PairRequest, PairResponse};
use crate::engine::{lock_store, SharedStore};

/// Returns `N` random bytes as lower case hex.
///
/// # Errors
///
/// Returns [`BridgeError::Random`] when the system random source fails.
fn random_hex<const N: usize>() -> Result<String, BridgeError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|_| BridgeError::Random)?;
    Ok(to_hex(&bytes))
}

/// Encodes bytes as lower case hex.
fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Returns the id of this install. The first call makes and saves it.
///
/// # Errors
///
/// Returns [`BridgeError`] when the id cannot be read, made or saved.
pub fn ensure_instance_id(store: &SharedStore) -> Result<String, BridgeError> {
    let store = lock_store(store);
    if let Some(id) = store.instance_id()? {
        return Ok(id);
    }
    let id = random_hex::<INSTANCE_BYTES>()?;
    store.set_instance_id(&id)?;
    Ok(id)
}

/// The hash that is saved in place of a token, so a copy of the database is no key.
pub(super) fn hash_token(token: &str) -> String {
    to_hex(&Sha256::digest(token.as_bytes()))
}

/// Returns `true` when `token` belongs to a paired browser.
///
/// Every saved hash is compared, and each comparison takes the same time, so the
/// time does not tell an attacker how close a guess is.
pub(super) fn token_matches(store: &SharedStore, token: &str) -> bool {
    let presented = hash_token(token);
    let saved = lock_store(store).paired_tokens().unwrap_or_default();
    let mut found = Choice::from(0);
    for hash in &saved {
        found |= hash.as_bytes().ct_eq(presented.as_bytes());
    }
    found.into()
}

/// Middleware that answers 401 unless the request carries a paired token.
pub(super) async fn require_token(
    State(state): State<Arc<BridgeState>>,
    request: Request,
    next: Next,
) -> Response {
    let presented = request
        .headers()
        .get(TOKEN_HEADER)
        .and_then(|value| value.to_str().ok());
    if presented
        .is_some_and(|token| token.len() <= MAX_TOKEN_LEN && token_matches(&state.store, token))
    {
        next.run(request).await
    } else {
        reject(StatusCode::UNAUTHORIZED, "missing or wrong token")
    }
}

/// Handles `GET /hello`: tells the extension which app and install this is. It needs no token.
pub(super) async fn hello(State(state): State<Arc<BridgeState>>) -> Json<HelloResponse> {
    Json(HelloResponse {
        app: APP_NAME,
        instance: state.instance.clone(),
        version: env!("CARGO_PKG_VERSION"),
    })
}

/// Handles `POST /pair`: asks the user, then gives the browser a token on Allow.
pub(super) async fn pair(State(state): State<Arc<BridgeState>>) -> Response {
    // Only one request may wait for the user at a time.
    let Ok(_slot) = state.pair_slot.try_acquire() else {
        return reject(
            StatusCode::TOO_MANY_REQUESTS,
            "another browser waits for approval",
        );
    };
    let (reply, answer) = oneshot::channel();
    let expired = CancellationToken::new();
    // Cancels when this handler ends for any reason, so the dialog closes by itself.
    let _expire = expired.clone().drop_guard();
    if state
        .pair_requests
        .send(PairRequest::new(reply, expired))
        .await
        .is_err()
    {
        return reject(StatusCode::SERVICE_UNAVAILABLE, "app cannot ask the user");
    }
    match tokio::time::timeout(state.pair_timeout, answer).await {
        Ok(Ok(true)) => issue_token(&state),
        _ => reject(StatusCode::FORBIDDEN, "pairing was not allowed"),
    }
}

/// Makes a token, saves its hash and returns the token.
fn issue_token(state: &BridgeState) -> Response {
    let Ok(token) = random_hex::<TOKEN_BYTES>() else {
        return reject(StatusCode::INTERNAL_SERVER_ERROR, "no random source");
    };
    let saved = lock_store(&state.store).add_paired_token(&hash_token(&token));
    match saved {
        Ok(()) => Json(PairResponse { token }).into_response(),
        Err(_) => reject(StatusCode::INTERNAL_SERVER_ERROR, "cannot save the pairing"),
    }
}
