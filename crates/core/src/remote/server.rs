//! The phone remote server: listener, routes and the checks before every handler.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::Instant;

use axum::extract::{ConnectInfo, DefaultBodyLimit, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{delete, get, post};
use axum::Router;
use tokio::net::TcpListener;
use tokio::sync::mpsc::Sender;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use super::auth::is_lan_address;
use super::constants::{MAX_BODY_BYTES, SESSION_COOKIE};
use super::handlers::{add, list, login, page, pause, reject, remove, resume};
use super::types::{Auth, RemoteError, RemoteRequest, Shared};

/// A running phone remote. Dropping it stops the server and closes the port.
pub struct RemoteServer {
    auth: Arc<Auth>,
    address: SocketAddr,
    cancel: CancellationToken,
    task: Option<JoinHandle<()>>,
}

impl RemoteServer {
    /// Starts listening on `address`. Call it inside the tokio runtime.
    ///
    /// # Errors
    ///
    /// Returns `RemoteError::PortBusy` when the port is taken, `RemoteError::Bind`
    /// when binding fails otherwise, and `RemoteError::Random` when the PIN cannot
    /// be drawn.
    pub async fn start(
        address: SocketAddr,
        requests: Sender<RemoteRequest>,
    ) -> Result<Self, RemoteError> {
        let listener = TcpListener::bind(address)
            .await
            .map_err(|source| match source.kind() {
                std::io::ErrorKind::AddrInUse => RemoteError::PortBusy {
                    port: address.port(),
                },
                _ => RemoteError::Bind {
                    port: address.port(),
                    source,
                },
            })?;
        // Read the real address back, since the caller may have asked for port 0.
        let address = listener.local_addr().map_err(|source| RemoteError::Bind {
            port: address.port(),
            source,
        })?;
        let auth = Arc::new(Auth::new()?);
        let cancel = CancellationToken::new();
        let shared = Shared {
            auth: auth.clone(),
            requests,
        };
        let task = tokio::spawn(run(listener, shared, cancel.clone()));
        Ok(Self {
            auth,
            address,
            cancel,
            task: Some(task),
        })
    }

    /// Returns the port the server listens on. It differs from the requested
    /// one when that was `0`.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.address.port()
    }

    /// Returns the PIN a phone must enter.
    #[must_use]
    pub fn pin(&self) -> String {
        self.auth.pin()
    }

    /// Replaces the PIN. Every phone has to log in again.
    ///
    /// # Errors
    ///
    /// Returns `RemoteError::Random` when the system random source fails.
    pub fn new_pin(&self) -> Result<String, RemoteError> {
        self.auth.rotate_pin()
    }

    /// Stops the server and waits until the port is free again.
    pub async fn stop(mut self) {
        self.cancel.cancel();
        if let Some(task) = self.task.take() {
            // The task only ends by the cancel above. A panic in it changes nothing now.
            drop(task.await);
        }
    }
}

impl Drop for RemoteServer {
    /// Stops the server when the handle goes away.
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// Returns the address of this computer on the local network, if it has one.
#[must_use]
pub fn lan_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // A UDP connect sends no packet. It only lets the system pick the outgoing
    // interface. The target is a documentation address that no host owns.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() && is_lan_address(IpAddr::V4(ip)) => Some(ip),
        _ => None,
    }
}

/// Serves requests until `cancel` fires.
async fn run(listener: TcpListener, shared: Shared, cancel: CancellationToken) {
    let app = router(shared).into_make_service_with_connect_info::<SocketAddr>();
    // Dropping the serve future closes the port and every open connection at once.
    // A failure of a running server has nobody left to tell.
    tokio::select! {
        () = cancel.cancelled() => {}
        result = axum::serve(listener, app) => drop(result),
    }
}

/// Builds the routes and wraps them in the body limit, LAN check and headers.
fn router(shared: Shared) -> Router {
    let api = Router::new()
        .route("/api/downloads", get(list).post(add))
        .route("/api/downloads/{id}/pause", post(pause))
        .route("/api/downloads/{id}/resume", post(resume))
        .route("/api/downloads/{id}", delete(remove))
        .route_layer(middleware::from_fn_with_state(
            shared.clone(),
            require_session,
        ));
    Router::new()
        .route("/", get(page))
        .route("/api/login", post(login))
        .merge(api)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn(require_lan))
        // Outermost, so a refusal carries the security headers too.
        .layer(middleware::from_fn(security_headers))
        .with_state(shared)
}

/// Adds the fixed security headers to every response.
async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    let fixed = [
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, "no-store"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    for (name, value) in fixed {
        headers.insert(name, HeaderValue::from_static(value));
    }
    // The page sets its own policy with a nonce. Everything else gets the strict one.
    if !headers.contains_key(header::CONTENT_SECURITY_POLICY) {
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'"),
        );
    }
    response
}

/// Refuses every peer that is not on a private network address.
async fn require_lan(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    if is_lan_address(peer.ip()) {
        next.run(request).await
    } else {
        reject(StatusCode::FORBIDDEN, "only the local network may connect")
    }
}

/// Reads the session token from the request cookies.
fn session_token(request: &Request) -> Option<&str> {
    let cookies = request.headers().get(header::COOKIE)?.to_str().ok()?;
    cookies.split(';').find_map(|pair| {
        let (name, value) = pair.trim().split_once('=')?;
        (name == SESSION_COOKIE).then_some(value)
    })
}

/// Refuses API calls that carry no live session.
async fn require_session(State(shared): State<Shared>, request: Request, next: Next) -> Response {
    let valid = session_token(&request)
        .is_some_and(|token| shared.auth.is_valid_session(token, Instant::now()));
    if valid {
        next.run(request).await
    } else {
        reject(StatusCode::UNAUTHORIZED, "enter the PIN first")
    }
}
