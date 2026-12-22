//! File names, the message and the timing of the single-instance check.

use std::time::Duration;

/// Holds the advisory lock. The OS frees it when the process ends, even after a crash.
pub(super) const LOCK_FILE: &str = "fetchstorm.lock";
/// Local socket of the running app, on Unix. Windows uses a named pipe instead.
#[cfg(unix)]
pub(super) const SOCKET_FILE: &str = "fetchstorm.sock";
/// Prefix of the Windows pipe name. The user name follows, so each account has its own pipe.
#[cfg(windows)]
pub(super) const PIPE_PREFIX: &str = "fetchstorm-";
/// What a second launch sends to the first one.
pub(super) const SHOW_MESSAGE: &str = "show";
/// Longest message the first instance reads.
pub(super) const MAX_MESSAGE_BYTES: u64 = 16;
/// How often a second launch tries to reach a first one that is still starting.
pub(super) const CONNECT_ATTEMPTS: u32 = 10;
/// Wait between two tries.
pub(super) const CONNECT_RETRY: Duration = Duration::from_millis(200);
