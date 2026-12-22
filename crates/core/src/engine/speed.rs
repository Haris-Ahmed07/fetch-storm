//! A short transfer that measures how fast a server sends a file.

use std::time::Instant;

use reqwest::header::RANGE;
use reqwest::{Client, Url};

use super::client::ensure_success;
use super::constants::{SPEED_TEST_MAX_BYTES, SPEED_TEST_MAX_DURATION};
use super::error::EngineError;
use super::progress::eta_secs;
use super::types::SpeedTest;

impl SpeedTest {
    /// Returns the measured speed in bytes per second.
    ///
    /// `None` when nothing arrived or no time passed, since the speed is unknown then.
    #[must_use]
    pub fn bytes_per_sec(&self) -> Option<u64> {
        let seconds = self.elapsed.as_secs_f64();
        (self.bytes > 0 && seconds > 0.0).then(|| (self.bytes as f64 / seconds) as u64)
    }

    /// Returns the estimated seconds to download `total` bytes at the measured speed.
    #[must_use]
    pub fn eta_for(&self, total: Option<u64>) -> Option<u64> {
        eta_secs(total, 0, self.bytes_per_sec()?)
    }
}

/// Reads up to 2 MiB or 2 seconds with a ranged `GET`, then drops the connection.
/// A server that ignores the range answers 200 and is cut off the same way.
///
/// # Errors
///
/// Returns an error when the server cannot be reached or answers with a failure.
pub(super) async fn measure(client: &Client, url: Url) -> Result<SpeedTest, EngineError> {
    let mut response = client
        .get(url)
        .header(RANGE, format!("bytes=0-{}", SPEED_TEST_MAX_BYTES - 1))
        .send()
        .await?;
    ensure_success(&response)?;
    // The clock starts when the reply begins, so connect time does not lower the speed.
    let started = Instant::now();
    let mut bytes = 0u64;
    while bytes < SPEED_TEST_MAX_BYTES {
        let Some(remaining) = SPEED_TEST_MAX_DURATION.checked_sub(started.elapsed()) else {
            break;
        };
        match tokio::time::timeout(remaining, response.chunk()).await {
            Ok(Ok(Some(chunk))) => bytes += chunk.len() as u64,
            Ok(Ok(None)) | Err(_) => break,
            Ok(Err(error)) => return Err(error.into()),
        }
    }
    Ok(SpeedTest {
        bytes,
        elapsed: started.elapsed(),
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn speed_and_estimate_come_from_bytes_over_time() {
        let test = SpeedTest {
            bytes: 2000,
            elapsed: Duration::from_secs(2),
        };
        assert_eq!(test.bytes_per_sec(), Some(1000));
        assert_eq!(test.eta_for(Some(10_000)), Some(10));
        assert_eq!(test.eta_for(None), None);
    }

    #[test]
    fn nothing_received_means_unknown_speed() {
        let test = SpeedTest {
            bytes: 0,
            elapsed: Duration::from_secs(1),
        };
        assert_eq!(test.bytes_per_sec(), None);
        assert_eq!(test.eta_for(Some(100)), None);
    }
}
