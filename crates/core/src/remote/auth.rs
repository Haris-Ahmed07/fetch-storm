//! PIN, sessions and the wrong-PIN lockout of the phone remote.
//!
//! Every secret comes from the operating system random source, and every
//! secret comparison takes the same time whatever the input is.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use subtle::ConstantTimeEq;

use super::constants::{
    LOCKOUT, MAX_FAILURES, MAX_SESSIONS, NONCE_BYTES, PIN_DIGITS, PIN_SAMPLE_LIMIT, PIN_SPACE,
    SESSION_BYTES, SESSION_TTL,
};
use super::types::{Auth, AuthState, LoginOutcome, RemoteError, Session};

/// Returns `true` for private network addresses: loopback, link-local and the
/// ranges that routers hand out. A phone on the same Wi-Fi has one of these.
#[must_use]
pub fn is_lan_address(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => is_private_v4(v4),
        IpAddr::V6(v6) => is_private_v6(v6),
    }
}

impl Auth {
    /// Creates an `Auth` with a fresh random PIN and no sessions.
    ///
    /// # Errors
    ///
    /// Returns `RemoteError::Random` when the system random source fails.
    pub fn new() -> Result<Self, RemoteError> {
        Ok(Self {
            state: Mutex::new(AuthState {
                pin: random_pin()?,
                sessions: Vec::new(),
                attempts: HashMap::new(),
            }),
        })
    }

    /// Returns the current PIN.
    pub fn pin(&self) -> String {
        self.lock().pin.clone()
    }

    /// Replaces the PIN and ends every phone session.
    ///
    /// # Errors
    ///
    /// Returns `RemoteError::Random` when the system random source fails.
    pub fn rotate_pin(&self) -> Result<String, RemoteError> {
        let pin = random_pin()?;
        let mut state = self.lock();
        state.pin.clone_from(&pin);
        state.sessions.clear();
        Ok(pin)
    }

    /// Checks a PIN from `ip` and opens a session when it is right.
    ///
    /// # Errors
    ///
    /// Returns `RemoteError::Random` when the system random source fails.
    pub fn login(
        &self,
        ip: IpAddr,
        attempt: &str,
        now: Instant,
    ) -> Result<LoginOutcome, RemoteError> {
        // Drawn before the lock, so a failing random source never holds it.
        let token = random_bytes::<SESSION_BYTES>()?;
        let mut state = self.lock();
        // Forget lockouts that have ended.
        state
            .attempts
            .retain(|_, a| a.locked_until.is_none_or(|t| t > now));
        if state
            .attempts
            .get(&ip)
            .is_some_and(|a| a.locked_until.is_some())
        {
            return Ok(LoginOutcome::Locked);
        }
        let correct: bool = state.pin.as_bytes().ct_eq(attempt.as_bytes()).into();
        if !correct {
            record_failure(&mut state, ip, now);
            return Ok(LoginOutcome::Denied);
        }
        state.attempts.remove(&ip);
        open_session(&mut state, token, now);
        Ok(LoginOutcome::Granted(to_hex(&token)))
    }

    /// Returns `true` when the hex token belongs to a live session. It compares
    /// against every session, so the time does not tell which one matched.
    pub fn is_valid_session(&self, token_hex: &str, now: Instant) -> bool {
        let Some(candidate) = from_hex(token_hex) else {
            return false;
        };
        let state = self.lock();
        let mut found = 0u8;
        for session in &state.sessions {
            let same = session.token.ct_eq(&candidate);
            let fresh = now.duration_since(session.created) < SESSION_TTL;
            found |= u8::from(bool::from(same) & fresh);
        }
        found == 1
    }

    /// Locks the state. A poisoned lock still holds valid data, so it is reused.
    fn lock(&self) -> MutexGuard<'_, AuthState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Counts a wrong PIN from `ip` and locks the address after too many.
fn record_failure(state: &mut AuthState, ip: IpAddr, now: Instant) {
    let entry = state.attempts.entry(ip).or_default();
    entry.failures += 1;
    if entry.failures >= MAX_FAILURES {
        entry.locked_until = Some(now + LOCKOUT);
    }
}

/// Stores a new session. Expired sessions go first, then the oldest one if full.
fn open_session(state: &mut AuthState, token: [u8; SESSION_BYTES], now: Instant) {
    state
        .sessions
        .retain(|s| now.duration_since(s.created) < SESSION_TTL);
    if state.sessions.len() >= MAX_SESSIONS {
        state.sessions.remove(0);
    }
    state.sessions.push(Session {
        token,
        created: now,
    });
}

/// Returns `true` for loopback, private and link-local IPv4 addresses.
fn is_private_v4(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_private() || ip.is_link_local()
}

/// Returns `true` for loopback, unique local and link-local IPv6 addresses.
fn is_private_v6(ip: Ipv6Addr) -> bool {
    let first = ip.segments()[0];
    // fc00::/7 is the unique local range, fe80::/10 is link-local.
    ip.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
}

/// Fills an array with bytes from the system random source.
///
/// # Errors
///
/// Returns `RemoteError::Random` when the system random source fails.
fn random_bytes<const N: usize>() -> Result<[u8; N], RemoteError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|_| RemoteError::Random)?;
    Ok(bytes)
}

/// Draws a PIN of `PIN_DIGITS` digits with an equal chance for every value.
///
/// # Errors
///
/// Returns `RemoteError::Random` when the system random source fails.
fn random_pin() -> Result<String, RemoteError> {
    loop {
        let sample = u32::from_le_bytes(random_bytes::<4>()?);
        if sample < PIN_SAMPLE_LIMIT {
            return Ok(format!(
                "{:0width$}",
                sample % PIN_SPACE,
                width = PIN_DIGITS
            ));
        }
    }
}

/// Returns a fresh random value for a page nonce.
///
/// # Errors
///
/// Returns `RemoteError::Random` when the system random source fails.
pub(super) fn random_nonce() -> Result<String, RemoteError> {
    Ok(to_hex(&random_bytes::<NONCE_BYTES>()?))
}

/// Encodes bytes as lower case hex.
fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Decodes a session token from hex. Returns `None` for any other text.
fn from_hex(text: &str) -> Option<[u8; SESSION_BYTES]> {
    if text.len() != SESSION_BYTES * 2 || !text.is_ascii() {
        return None;
    }
    let mut bytes = [0u8; SESSION_BYTES];
    for (slot, pair) in bytes.iter_mut().zip(text.as_bytes().chunks(2)) {
        let pair = std::str::from_utf8(pair).ok()?;
        *slot = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().expect("ip")
    }

    #[test]
    fn only_private_addresses_pass_the_lan_check() {
        for allowed in [
            "10.0.0.5",
            "10.255.255.255",
            "172.16.0.1",
            "172.31.255.254",
            "192.168.1.20",
            "169.254.3.4",
            "127.0.0.1",
            "::1",
            "fd12:3456::1",
            "fc00::1",
            "fe80::1",
            "::ffff:192.168.1.5",
        ] {
            assert!(is_lan_address(ip(allowed)), "{allowed}");
        }
        for refused in [
            "8.8.8.8",
            "172.15.0.1",
            "172.32.0.1",
            "192.169.0.1",
            "11.0.0.1",
            "100.64.0.1",
            "2001:4860:4860::8888",
            "fec0::1",
            "::ffff:8.8.8.8",
            "0.0.0.0",
        ] {
            assert!(!is_lan_address(ip(refused)), "{refused}");
        }
    }

    #[test]
    fn a_pin_has_six_digits() {
        for _ in 0..50 {
            let pin = random_pin().expect("pin");
            assert_eq!(pin.len(), PIN_DIGITS);
            assert!(pin.bytes().all(|b| b.is_ascii_digit()));
        }
    }

    #[test]
    fn the_right_pin_gives_a_working_32_byte_token() {
        let auth = Auth::new().expect("auth");
        let now = Instant::now();
        let LoginOutcome::Granted(token) =
            auth.login(ip("10.0.0.2"), &auth.pin(), now).expect("login")
        else {
            panic!("login refused");
        };
        assert_eq!(token.len(), SESSION_BYTES * 2);
        assert!(auth.is_valid_session(&token, now));
        assert!(!auth.is_valid_session(&"0".repeat(SESSION_BYTES * 2), now));
        assert!(!auth.is_valid_session("zz", now));
        assert!(!auth.is_valid_session("", now));
    }

    #[test]
    fn a_session_ends_after_its_lifetime() {
        let auth = Auth::new().expect("auth");
        let now = Instant::now();
        let LoginOutcome::Granted(token) =
            auth.login(ip("10.0.0.2"), &auth.pin(), now).expect("login")
        else {
            panic!("login refused");
        };
        assert!(!auth.is_valid_session(&token, now + SESSION_TTL));
    }

    #[test]
    fn five_wrong_pins_lock_the_address_until_the_lockout_ends() {
        let auth = Auth::new().expect("auth");
        let now = Instant::now();
        let phone = ip("192.168.1.9");
        let wrong = if auth.pin() == "000000" {
            "111111"
        } else {
            "000000"
        };
        for _ in 0..MAX_FAILURES {
            assert_eq!(
                auth.login(phone, wrong, now).expect("login"),
                LoginOutcome::Denied
            );
        }
        // Even the right PIN fails while locked.
        assert_eq!(
            auth.login(phone, &auth.pin(), now).expect("login"),
            LoginOutcome::Locked
        );
        // Another address is not affected.
        assert!(matches!(
            auth.login(ip("192.168.1.10"), &auth.pin(), now)
                .expect("login"),
            LoginOutcome::Granted(_)
        ));
        let later = now + LOCKOUT + Duration::from_secs(1);
        assert!(matches!(
            auth.login(phone, &auth.pin(), later).expect("login"),
            LoginOutcome::Granted(_)
        ));
    }

    #[test]
    fn a_new_pin_ends_all_sessions() {
        let auth = Auth::new().expect("auth");
        let now = Instant::now();
        let LoginOutcome::Granted(token) =
            auth.login(ip("10.0.0.2"), &auth.pin(), now).expect("login")
        else {
            panic!("login refused");
        };
        let old = auth.pin();
        let fresh = auth.rotate_pin().expect("rotate");
        assert_eq!(auth.pin(), fresh);
        assert!(!auth.is_valid_session(&token, now));
        // Rare, but a new PIN may equal the old one. Then only the sessions matter.
        assert!(
            old == fresh
                || auth.login(ip("10.0.0.2"), &old, now).expect("login") == LoginOutcome::Denied
        );
    }

    #[test]
    fn hex_decoding_rejects_bad_text() {
        assert!(from_hex(&"ab".repeat(SESSION_BYTES)).is_some());
        assert!(from_hex(&"ab".repeat(SESSION_BYTES - 1)).is_none());
        assert!(from_hex(&"g".repeat(SESSION_BYTES * 2)).is_none());
        assert!(from_hex(&"\u{e9}".repeat(SESSION_BYTES)).is_none());
    }
}
