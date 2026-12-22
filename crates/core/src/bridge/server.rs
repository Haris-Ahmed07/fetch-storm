//! The listener, the routes and the origin check.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Request};
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use super::constants::{
    ALLOWED_ORIGIN_PREFIXES, BRIDGE_PORTS, MAX_BODY_BYTES, PAIR_SLOTS, PAIR_TIMEOUT, SEC_FETCH_SITE,
};
use super::handlers::{add, ping, reject};
use super::pairing::{ensure_instance_id, hello, pair, require_token};
use super::types::{BridgeConfig, BridgeError, BridgeState};

/// Runs the bridge on the first free port of [`BRIDGE_PORTS`] until `shutdown` is cancelled.
///
/// # Errors
///
/// Returns an error when no port can be bound, the install id cannot be made, or the
/// server fails.
pub async fn serve(config: BridgeConfig, shutdown: CancellationToken) -> Result<(), BridgeError> {
    let instance = ensure_instance_id(&config.store)?;
    let ports: Vec<u16> = BRIDGE_PORTS
        .filter(|port| Some(*port) != config.skip_port)
        .collect();
    let listener = bind_first_free(&ports).await?;
    let state = Arc::new(BridgeState {
        links: config.links,
        pair_requests: config.pair_requests,
        store: config.store,
        instance,
        pair_slot: Semaphore::new(PAIR_SLOTS),
        pair_timeout: PAIR_TIMEOUT,
    });
    serve_listener(listener, state, shutdown).await
}

/// Binds the first port of `ports` that is free.
///
/// # Errors
///
/// Returns [`BridgeError::NoFreePort`] when all are busy, or [`BridgeError::Bind`]
/// for any other failure.
pub(super) async fn bind_first_free(ports: &[u16]) -> Result<TcpListener, BridgeError> {
    for port in ports {
        match bind(*port).await {
            Err(BridgeError::PortBusy { .. }) => {}
            result => return result,
        }
    }
    Err(BridgeError::NoFreePort {
        first: *BRIDGE_PORTS.start(),
        last: *BRIDGE_PORTS.end(),
    })
}

/// Binds `127.0.0.1` only. The port is a parameter so tests can use a free one.
///
/// # Errors
///
/// Returns [`BridgeError::PortBusy`] or [`BridgeError::Bind`] when binding fails.
pub(super) async fn bind(port: u16) -> Result<TcpListener, BridgeError> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpListener::bind(address)
        .await
        .map_err(|source| match source.kind() {
            std::io::ErrorKind::AddrInUse => BridgeError::PortBusy { port },
            _ => BridgeError::Bind { port, source },
        })
}

/// Serves the routes on `listener` until `shutdown` is cancelled.
///
/// # Errors
///
/// Returns [`BridgeError::Serve`] when the server fails.
pub(super) async fn serve_listener(
    listener: TcpListener,
    state: Arc<BridgeState>,
    shutdown: CancellationToken,
) -> Result<(), BridgeError> {
    // Only `/hello` and `/pair` work without a token.
    let paired = Router::new()
        .route("/ping", get(ping))
        .route("/add", post(add))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_token));
    let app = Router::new()
        .route("/hello", get(hello))
        .route("/pair", post(pair))
        .merge(paired)
        .layer(middleware::from_fn(require_extension_origin))
        // The `Bytes` extractor enforces this limit and answers 413.
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(state);
    axum::serve(listener, app)
        .with_graceful_shutdown(async move { shutdown.cancelled().await })
        .await
        .map_err(BridgeError::Serve)
}

/// Middleware that refuses requests that do not come from a browser extension.
async fn require_extension_origin(request: Request, next: Next) -> Response {
    if is_from_extension(request.headers()) {
        next.run(request).await
    } else {
        reject(StatusCode::FORBIDDEN, "origin not allowed")
    }
}

/// Returns `true` for requests that come from a browser extension.
///
/// Firefox sends the extension `Origin`. Chrome sends no `Origin` at all for an
/// extension with host permissions, but marks the request `Sec-Fetch-Site: none`.
/// A web page always sends a web `Origin` or a `cross-site` mark, so it is refused.
pub(super) fn is_from_extension(headers: &header::HeaderMap) -> bool {
    match headers.get(header::ORIGIN) {
        Some(origin) => origin.to_str().is_ok_and(|origin| {
            ALLOWED_ORIGIN_PREFIXES
                .iter()
                .any(|prefix| origin.starts_with(prefix))
        }),
        None => headers
            .get(SEC_FETCH_SITE)
            .is_some_and(|site| site.as_bytes() == b"none"),
    }
}
