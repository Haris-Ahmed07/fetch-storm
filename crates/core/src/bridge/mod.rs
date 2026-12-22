//! Local HTTP bridge: the browser extension posts download links here.
//!
//! The listener binds to `127.0.0.1` only. Every request must come from a browser
//! extension, because a normal web page cannot forge the `Origin` header and so
//! cannot make the app download arbitrary links.
//!
//! The app binds the first free port of [`BRIDGE_PORTS`]. A browser must pair first:
//! the user allows it in the app window, and the browser gets a secret token that every
//! later request carries. This keeps other local users out.

mod constants;
mod handlers;
mod pairing;
#[cfg(test)]
mod pairing_tests;
mod server;
#[cfg(test)]
mod tests;
mod types;

pub use constants::{BRIDGE_PORTS, MAX_BODY_BYTES, MAX_URLS};
pub use pairing::ensure_instance_id;
pub use server::serve;
pub use types::{BridgeConfig, BridgeError, IncomingLinks, PairRequest};
