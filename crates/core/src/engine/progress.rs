//! Progress events and the speed estimate that feeds them.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use tokio::sync::mpsc;

use super::constants::SPEED_WINDOW;
use super::segments::SharedProgress;
use super::types::ProgressEvent;

/// Moving average of the speed over a short time window.
pub(super) struct SpeedMeter {
    window: Duration,
    samples: VecDeque<(Instant, u64)>,
}

impl SpeedMeter {
    /// Creates a meter that averages over `window`.
    pub fn new(window: Duration) -> Self {
        Self {
            window,
            samples: VecDeque::new(),
        }
    }

    /// Records the running byte total and returns bytes per second.
    pub fn record(&mut self, now: Instant, total_bytes: u64) -> u64 {
        self.samples.push_back((now, total_bytes));
        // Drop samples older than the window, but keep one to measure against.
        while self.samples.len() > 1
            && self
                .samples
                .front()
                .is_some_and(|(at, _)| now.duration_since(*at) > self.window)
        {
            self.samples.pop_front();
        }
        let Some(&(oldest_at, oldest_bytes)) = self.samples.front() else {
            return 0;
        };
        let seconds = now.duration_since(oldest_at).as_secs_f64();
        if seconds <= 0.0 {
            return 0;
        }
        (total_bytes.saturating_sub(oldest_bytes) as f64 / seconds) as u64
    }
}

/// Returns the seconds left at `speed`, or `None` when the size or speed is unknown.
pub(super) fn eta_secs(total: Option<u64>, downloaded: u64, speed: u64) -> Option<u64> {
    let remaining = total?.saturating_sub(downloaded);
    (speed > 0).then(|| remaining.div_ceil(speed))
}

/// Turns counters into events on a channel.
pub(super) struct Reporter<'a> {
    meter: SpeedMeter,
    total: Option<u64>,
    validator: Option<String>,
    notice: Option<&'static str>,
    events: &'a mpsc::Sender<ProgressEvent>,
}

impl<'a> Reporter<'a> {
    /// Creates a reporter that sends its events on `events`.
    pub fn new(
        total: Option<u64>,
        validator: Option<String>,
        notice: Option<&'static str>,
        events: &'a mpsc::Sender<ProgressEvent>,
    ) -> Self {
        Self {
            meter: SpeedMeter::new(SPEED_WINDOW),
            total,
            validator,
            notice,
            events,
        }
    }

    /// Sends one event with the current counters, dropping it when the queue is full.
    pub fn report(&mut self, progress: &SharedProgress) {
        let downloaded = progress.downloaded_total();
        let speed = self.meter.record(Instant::now(), downloaded);
        let event = ProgressEvent {
            downloaded_bytes: downloaded,
            total_bytes: self.total,
            speed_bytes_per_sec: speed,
            eta_secs: eta_secs(self.total, downloaded, speed),
            segments: progress.snapshot(),
            validator: self.validator.clone(),
            notice: self.notice,
            peers: None,
        };
        // A full queue only drops one event, and the next tick sends a newer one.
        let _ = self.events.try_send(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_is_bytes_over_window() {
        let start = Instant::now();
        let mut meter = SpeedMeter::new(Duration::from_secs(3));
        assert_eq!(meter.record(start, 0), 0);
        assert_eq!(meter.record(start + Duration::from_secs(1), 1000), 1000);
        assert_eq!(meter.record(start + Duration::from_secs(2), 4000), 2000);
    }

    #[test]
    fn old_samples_leave_the_window() {
        let start = Instant::now();
        let mut meter = SpeedMeter::new(Duration::from_secs(3));
        meter.record(start, 0);
        meter.record(start + Duration::from_secs(1), 1_000_000);
        // The fast burst is more than 3 seconds old, so only the idle tail counts.
        let speed = meter.record(start + Duration::from_secs(5), 1_000_000);
        assert_eq!(speed, 0);
    }

    #[test]
    fn eta_needs_total_and_speed() {
        assert_eq!(eta_secs(Some(1000), 0, 100), Some(10));
        assert_eq!(eta_secs(Some(1001), 0, 100), Some(11));
        assert_eq!(eta_secs(Some(1000), 1000, 100), Some(0));
        assert_eq!(eta_secs(None, 0, 100), None);
        assert_eq!(eta_secs(Some(1000), 0, 0), None);
    }
}
