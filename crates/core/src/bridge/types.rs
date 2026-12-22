//! Request, reply and error types of the bridge.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::mpsc::Sender;
use tokio::sync::{oneshot, Semaphore};
use tokio_util::sync::CancellationToken;

use crate::engine::SharedStore;
use crate::store::StoreError;

/// Links received from the browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingLinks {
    /// The links to add, in request order.
    pub urls: Vec<String>,
    /// Page the links came from, if the extension sent it.
    pub referrer: Option<String>,
}

/// Why the bridge could not start or stopped.
#[derive(Debug, Error)]
pub enum BridgeError {
    /// Another program already listens on the port.
    #[error("port {port} is busy: another FetchStorm window or program uses it")]
    PortBusy {
        /// The port that could not be bound.
        port: u16,
    },
    /// Binding failed for a reason other than a busy port.
    #[error("cannot listen on 127.0.0.1:{port}: {source}")]
    Bind {
        /// The port that could not be bound.
        port: u16,
        /// The underlying I/O error.
        source: std::io::Error,
    },
    /// Every port of the range is taken.
    #[error("ports {first} to {last} are all busy: other FetchStorm windows or programs use them")]
    NoFreePort {
        /// First port of the range.
        first: u16,
        /// Last port of the range.
        last: u16,
    },
    /// The system random source failed.
    #[error("the system random source failed")]
    Random,
    /// The install id could not be read or saved.
    #[error("cannot use the bridge settings: {0}")]
    Settings(#[from] StoreError),
    /// The server stopped because of an I/O error.
    #[error("bridge server failed: {0}")]
    Serve(std::io::Error),
}

/// What the app hands to [`serve`](super::serve).
pub struct BridgeConfig {
    /// Receives the links the browser sends.
    pub links: Sender<IncomingLinks>,
    /// Receives each pairing request, so the window can ask the user.
    pub pair_requests: Sender<PairRequest>,
    /// Holds the install id and the paired tokens.
    pub store: SharedStore,
    /// A port the bridge must not take, for example the port of the phone remote.
    pub skip_port: Option<u16>,
}

/// A browser asks to pair. The window shows it and answers with [`PairRequest::answer`].
#[derive(Clone)]
pub struct PairRequest {
    reply: Arc<Mutex<Option<oneshot::Sender<bool>>>>,
    expired: CancellationToken,
}

impl PairRequest {
    pub(super) fn new(reply: oneshot::Sender<bool>, expired: CancellationToken) -> Self {
        Self {
            reply: Arc::new(Mutex::new(Some(reply))),
            expired,
        }
    }

    /// Allows or denies the browser. Only the first answer counts.
    pub fn answer(&self, allow: bool) {
        let reply = self
            .reply
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(reply) = reply {
            // The browser may have given up already. Then nobody needs the answer.
            reply.send(allow).ok();
        }
    }

    /// Cancelled when the request ends: answered, timed out or abandoned by the browser.
    #[must_use]
    pub fn expired(&self) -> &CancellationToken {
        &self.expired
    }
}

impl std::fmt::Debug for PairRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairRequest").finish_non_exhaustive()
    }
}

impl PartialEq for PairRequest {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.reply, &other.reply)
    }
}

/// What the handlers share.
pub(super) struct BridgeState {
    pub(super) links: Sender<IncomingLinks>,
    pub(super) pair_requests: Sender<PairRequest>,
    pub(super) store: SharedStore,
    pub(super) instance: String,
    /// Holds the one place for a waiting pairing request.
    pub(super) pair_slot: Semaphore,
    /// A parameter so tests need not wait two minutes.
    pub(super) pair_timeout: Duration,
}

/// Body of `POST /add`.
#[derive(Debug, Deserialize)]
pub(super) struct AddRequest {
    pub(super) urls: Vec<String>,
    pub(super) referrer: Option<String>,
}

/// Body of the `GET /ping` reply.
#[derive(Serialize)]
pub(super) struct PingResponse {
    pub(super) app: &'static str,
    pub(super) version: &'static str,
}

/// Body of the `GET /hello` reply.
#[derive(Serialize)]
pub(super) struct HelloResponse {
    pub(super) app: &'static str,
    pub(super) instance: String,
    pub(super) version: &'static str,
}

/// Body of the `POST /pair` reply.
#[derive(Serialize)]
pub(super) struct PairResponse {
    pub(super) token: String,
}

/// Body of the `POST /add` reply.
#[derive(Serialize)]
pub(super) struct AddResponse {
    pub(super) accepted: usize,
}

/// Body of every error reply.
#[derive(Serialize)]
pub(super) struct ErrorBody {
    pub(super) error: String,
}
