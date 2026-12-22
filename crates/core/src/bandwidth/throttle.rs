//! The token bucket of one job and the counter for jobs that cannot be paced.

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::constants::{BURST_SECS, RECHECK};
use super::sync::lock;
use super::types::{Bucket, Throttle, TotalCounter};
use crate::model::Priority;

/// Inverse of `Priority::rank`. Unknown ranks map to the lowest priority.
fn priority_from_rank(rank: u8) -> Priority {
    match rank {
        0 => Priority::High,
        1 => Priority::Normal,
        _ => Priority::Low,
    }
}

impl Throttle {
    /// Creates an uncapped throttle for a job of the given priority.
    #[must_use]
    pub fn new(priority: Priority) -> Arc<Self> {
        Self::with_parent(priority, None)
    }

    /// Creates a throttle whose reads also wait for the bucket of `parent`.
    pub(super) fn with_parent(priority: Priority, parent: Option<Arc<Throttle>>) -> Arc<Self> {
        Arc::new(Self {
            parent,
            priority: AtomicU8::new(priority.rank() as u8),
            cap: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            bucket: Mutex::new(Bucket {
                tokens: 0.0,
                last: Instant::now(),
            }),
        })
    }

    /// Creates a throttle that nothing ever sets a cap on.
    #[must_use]
    pub fn unlimited() -> Arc<Self> {
        Self::new(Priority::Normal)
    }

    /// Returns the priority the allocator currently uses for this job.
    #[must_use]
    pub fn priority(&self) -> Priority {
        priority_from_rank(self.priority.load(Ordering::Relaxed))
    }

    /// Sets the priority the allocator uses for this job.
    pub(crate) fn set_priority(&self, priority: Priority) {
        self.priority
            .store(priority.rank() as u8, Ordering::Relaxed);
    }

    /// Returns the cap in bytes per second, if there is one.
    #[must_use]
    pub fn cap(&self) -> Option<u64> {
        Some(self.cap.load(Ordering::Relaxed)).filter(|&cap| cap > 0)
    }

    /// Sets the cap in bytes per second. `None` removes it.
    pub(crate) fn set_cap(&self, cap: Option<u64>) {
        self.cap.store(cap.unwrap_or(0), Ordering::Relaxed);
    }

    /// Returns the speed limit for a job that cannot be paced: the lower of its own
    /// cap and the limit for all jobs.
    #[must_use]
    pub fn effective_cap(&self) -> Option<u64> {
        let shared = self.parent.as_ref().and_then(|parent| parent.cap());
        match (self.cap(), shared) {
            (Some(own), Some(shared)) => Some(own.min(shared)),
            (own, shared) => own.or(shared),
        }
    }

    /// Returns the bytes counted so far.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    /// Counts bytes of a job that cannot be paced, like a child process.
    pub fn count(&self, bytes: u64) {
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
    }

    /// Counts the bytes, then waits until the cap allows them.
    ///
    /// The wait is cut in short steps that read the cap again, so a cap that rises
    /// or goes away frees a waiting reader within `RECHECK`, not after its old debt.
    pub async fn pace(&self, bytes: u64) {
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
        // Charge the job bucket and the shared bucket, then wait out the larger debt.
        let now = Instant::now();
        self.charge(bytes, now);
        if let Some(parent) = &self.parent {
            parent.charge(bytes, now);
        }
        loop {
            let now = Instant::now();
            let shared = self
                .parent
                .as_ref()
                .map_or(Duration::ZERO, |p| p.debt_wait(now));
            let wait = self.debt_wait(now).max(shared);
            if wait.is_zero() {
                return;
            }
            tokio::time::sleep(wait.min(RECHECK)).await;
        }
    }

    /// Takes `bytes` from the bucket. The bucket may go below zero, which is a debt.
    fn charge(&self, bytes: u64, now: Instant) {
        let mut bucket = lock(&self.bucket);
        let Some(rate) = self.cap() else {
            // No cap means no debt, so a cap set later starts clean.
            bucket.tokens = 0.0;
            bucket.last = now;
            return;
        };
        refill(&mut bucket, rate as f64, now);
        bucket.tokens -= bytes as f64;
    }

    /// Returns how long until the debt is paid at the current cap.
    fn debt_wait(&self, now: Instant) -> Duration {
        let Some(rate) = self.cap() else {
            return Duration::ZERO;
        };
        let rate = rate as f64;
        let mut bucket = lock(&self.bucket);
        refill(&mut bucket, rate, now);
        if bucket.tokens >= 0.0 {
            Duration::ZERO
        } else {
            Duration::from_secs_f64(-bucket.tokens / rate)
        }
    }
}

impl TotalCounter {
    /// Counts the growth of `total` on `throttle`.
    pub fn feed(&mut self, throttle: &Throttle, total: u64) {
        // The first total is what was on disk before, not a download.
        let bytes = match self.last {
            None => 0,
            Some(last) if total >= last => total - last,
            Some(_) => total,
        };
        self.last = Some(total);
        throttle.count(bytes);
    }
}

/// Adds the tokens earned since the last call, up to the burst size.
fn refill(bucket: &mut Bucket, rate: f64, now: Instant) {
    let elapsed = now.saturating_duration_since(bucket.last).as_secs_f64();
    bucket.last = now;
    bucket.tokens = (bucket.tokens + elapsed * rate).min(rate * BURST_SECS);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bandwidth::Allocator;

    #[test]
    fn the_bucket_makes_the_reader_wait_for_the_bytes_it_took() {
        let throttle = Throttle::unlimited();
        let start = Instant::now();
        throttle.charge(1000, start);
        assert_eq!(throttle.debt_wait(start), Duration::ZERO);

        throttle.set_cap(Some(1000));
        // The bucket starts empty, so 500 bytes cost half a second.
        throttle.charge(500, start);
        let wait = throttle.debt_wait(start);
        assert!((wait.as_secs_f64() - 0.5).abs() < 0.01, "{wait:?}");
        // A higher cap shortens the wait at once.
        throttle.set_cap(Some(5000));
        assert!(throttle.debt_wait(start) < Duration::from_millis(150));
        // Later the debt is paid and a burst of 250 bytes is free.
        let later = start + Duration::from_secs(2);
        throttle.set_cap(Some(1000));
        throttle.charge(200, later);
        assert_eq!(throttle.debt_wait(later), Duration::ZERO);
        // No cap, no wait.
        throttle.set_cap(None);
        throttle.charge(1_000_000, later);
        assert_eq!(throttle.debt_wait(later), Duration::ZERO);
    }

    #[tokio::test]
    async fn the_global_bucket_slows_a_read_even_without_a_job_cap() {
        let allocator = Allocator::new();
        allocator.set_global_limit(Some(100_000));
        let job = allocator.register(1, Priority::Normal);

        let started = Instant::now();
        // 50 KB at 100 KB/s is half a second, minus the free burst of a quarter second.
        job.pace(50_000).await;

        assert!(started.elapsed() >= Duration::from_millis(200));
        assert_eq!(job.bytes(), 50_000);
    }

    #[test]
    fn a_total_that_starts_again_counts_in_full() {
        let throttle = Throttle::unlimited();
        let mut counter = TotalCounter::default();
        for total in [500, 600, 800, 50, 90] {
            counter.feed(&throttle, total);
        }
        assert_eq!(throttle.bytes(), 100 + 200 + 50 + 40);
    }
}
