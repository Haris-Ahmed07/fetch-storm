//! Phone remote: a small web page on the local network to watch and steer downloads.
//!
//! The server is off until the user turns it on. Only private network addresses
//! may connect, every API call needs a session from the PIN login, and the page
//! never handles file system paths. The connection is plain HTTP, so it is meant
//! for a trusted Wi-Fi only.

mod auth;
mod constants;
mod handlers;
mod server;
mod types;

#[cfg(test)]
mod tests;

pub use auth::is_lan_address;
pub use constants::{LOCKOUT, MAX_BODY_BYTES, MAX_FAILURES, MAX_URLS, PIN_DIGITS};
pub use server::{lan_address, RemoteServer};
pub use types::{LoginOutcome, RemoteCommand, RemoteError, RemoteReply, RemoteRequest, RemoteRow};
