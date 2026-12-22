//! Data types of the phone remote: errors, commands, replies and shared state.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::mpsc::Sender;
use tokio::sync::oneshot;

use super::constants::SESSION_BYTES;

/// Why the remote server or its secrets could not be set up.
#[derive(Debug, Error)]
pub enum RemoteError {
    /// Another program already listens on the port.
    #[error("port {port} is busy: another program uses it")]
    PortBusy { port: u16 },
    /// Binding the listener failed for another reason.
    #[error("cannot listen on port {port}: {source}")]
    Bind { port: u16, source: std::io::Error },
    /// The operating system could not supply random bytes.
    #[error("the system random source failed")]
    Random,
}

/// One download as the phone sees it. It holds no link and no path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemoteRow {
    /// Row id in the download store.
    pub id: i64,
    pub name: String,
    /// Status name shown on the page.
    pub status: &'static str,
    /// Bytes downloaded so far.
    pub downloaded: u64,
    /// Total size in bytes, when known.
    pub total: Option<u64>,
    /// Current speed in bytes per second.
    pub speed: u64,
}

/// An action the phone asks the app to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteCommand {
    /// Send back every download as a `RemoteRow`.
    List,
    /// Links that passed `validate_url`. The app adds them with its default options.
    Add(Vec<String>),
    /// Pause the download with this row id.
    Pause(i64),
    /// Resume the download with this row id.
    Resume(i64),
    /// Remove the row. The finished file stays.
    Delete(i64),
}

/// The app's answer to a `RemoteCommand`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteReply {
    /// The downloads, for `RemoteCommand::List`.
    Rows(Vec<RemoteRow>),
    /// The command ran and has nothing to return.
    Done,
}

/// A command and the way back to the phone. The app answers on `reply`.
pub struct RemoteRequest {
    pub command: RemoteCommand,
    /// Carries the answer, or a message that is never shown to the phone.
    pub reply: oneshot::Sender<Result<RemoteReply, String>>,
}

/// The result of one login attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginOutcome {
    /// The PIN was right. The text is the session token as lower case hex.
    Granted(String),
    /// The PIN was wrong.
    Denied,
    /// The address sent too many wrong PINs and must wait.
    Locked,
}

/// State every request handler shares.
#[derive(Clone)]
pub(super) struct Shared {
    pub(super) auth: Arc<Auth>,
    pub(super) requests: Sender<RemoteRequest>,
}

/// JSON body of every refusal.
#[derive(Serialize)]
pub(super) struct ErrorBody {
    pub(super) error: String,
}

/// JSON body of the login request.
#[derive(Deserialize)]
pub(super) struct LoginRequest {
    pub(super) pin: String,
}

/// JSON body of the add request.
#[derive(Deserialize)]
pub(super) struct AddRequest {
    pub(super) urls: Vec<String>,
}

/// One logged-in phone.
pub(super) struct Session {
    pub(super) token: [u8; SESSION_BYTES],
    pub(super) created: Instant,
}

/// Wrong-PIN count and lockout of one address.
#[derive(Default)]
pub(super) struct Attempts {
    pub(super) failures: u32,
    pub(super) locked_until: Option<Instant>,
}

/// Everything behind the `Auth` lock.
pub(super) struct AuthState {
    pub(super) pin: String,
    pub(super) sessions: Vec<Session>,
    pub(super) attempts: HashMap<IpAddr, Attempts>,
}

/// Holds the PIN, the live sessions and the lockout state of the phone remote.
pub(super) struct Auth {
    pub(super) state: Mutex<AuthState>,
}
