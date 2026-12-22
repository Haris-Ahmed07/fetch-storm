//! Ports, limits and header values of the bridge.

use std::ops::RangeInclusive;
use std::time::Duration;

/// Ports the bridge may use. The app binds the first free one, so two user
/// accounts on one computer can each run an app. The extension scans the same range.
pub const BRIDGE_PORTS: RangeInclusive<u16> = 51735..=51744;
/// Largest accepted request body.
pub const MAX_BODY_BYTES: usize = 64 * 1024;
/// Most links accepted in one request.
pub const MAX_URLS: usize = 100;

/// Name reported by `/ping`, so the extension can tell the app from another listener.
pub(super) const APP_NAME: &str = "fetchstorm";
/// Header Chrome sets on extension requests that carry no `Origin`.
pub(super) const SEC_FETCH_SITE: &str = "sec-fetch-site";
/// `Origin` prefixes that identify a browser extension.
pub(super) const ALLOWED_ORIGIN_PREFIXES: [&str; 2] = ["chrome-extension://", "moz-extension://"];
/// Link schemes accepted besides magnet links.
pub(super) const ALLOWED_SCHEMES: [&str; 2] = ["http", "https"];
/// Start of a magnet link.
pub(super) const MAGNET_PREFIX: &str = "magnet:?";
/// Header that carries the pairing token.
pub(super) const TOKEN_HEADER: &str = "x-fetchstorm-token";
/// Longest token text the bridge looks at. A real token is 64 characters.
pub(super) const MAX_TOKEN_LEN: usize = 128;
/// Random bytes in a pairing token.
pub(super) const TOKEN_BYTES: usize = 32;
/// Random bytes in the id of an install.
pub(super) const INSTANCE_BYTES: usize = 16;
/// How long a pairing request waits for the user before it is refused.
pub(super) const PAIR_TIMEOUT: Duration = Duration::from_secs(120);
/// Most pairing requests waiting for the user. Others get "too many requests".
pub(super) const PAIR_SLOTS: usize = 1;
