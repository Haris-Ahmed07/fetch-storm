//! Limits, timings and fixed texts of the phone remote.

use std::time::Duration;

/// Largest accepted request body.
pub const MAX_BODY_BYTES: usize = 64 * 1024;
/// Most links accepted in one request.
pub const MAX_URLS: usize = 20;
/// Longest accepted link, in bytes.
pub(super) const MAX_URL_LEN: usize = 2048;
/// How long a request waits for the app to answer. Adding a link probes the link host.
pub(super) const REPLY_TIMEOUT: Duration = Duration::from_secs(30);
/// Name of the session cookie.
pub(super) const SESSION_COOKIE: &str = "fs_session";
/// The phone page. It holds a nonce placeholder that every response replaces.
pub(super) const PAGE: &str = include_str!("page.html");
/// The placeholder for the page nonce inside `PAGE`.
pub(super) const NONCE_MARK: &str = "{{nonce}}";
/// The only failure text a phone sees when the cause could leak details.
pub(super) const GENERIC_FAILURE: &str = "The app could not do that.";
/// Length of a page nonce in bytes, before hex encoding.
pub(super) const NONCE_BYTES: usize = 16;

/// Number of digits in a PIN.
pub const PIN_DIGITS: usize = 6;
/// Length of a session token in bytes, before hex encoding.
pub(super) const SESSION_BYTES: usize = 32;
/// Wrong PINs one address may send before it is locked.
pub const MAX_FAILURES: u32 = 5;
/// How long an address stays locked after too many wrong PINs.
pub const LOCKOUT: Duration = Duration::from_secs(5 * 60);
/// How long a session stays valid after login.
pub(super) const SESSION_TTL: Duration = Duration::from_secs(12 * 60 * 60);
/// The oldest session is dropped when more phones log in than this.
pub(super) const MAX_SESSIONS: usize = 32;
/// Biggest multiple of 10^6 that fits in a u32. Larger samples are redrawn, so
/// every PIN is equally likely.
pub(super) const PIN_SAMPLE_LIMIT: u32 = 4_294_000_000;
/// Number of distinct PINs.
pub(super) const PIN_SPACE: u32 = 1_000_000;
