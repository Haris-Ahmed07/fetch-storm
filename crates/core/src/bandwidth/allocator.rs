//! The allocator: registers jobs, measures them every tick and sets their caps.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

use tokio::runtime::Handle;
use tokio::task::JoinHandle;

use super::constants::{ALLOCATOR_INTERVAL, SMOOTHING};
use super::sync::lock;
use super::types::{Allocator, Controller, Entry, JobSample, State, Throttle};
use crate::model::Priority;

impl State {
    /// Returns one sample per job, in job id order.
    fn samples(&self) -> Vec<JobSample> {
        self.jobs
            .values()
            .map(|entry| JobSample {
                priority: entry.throttle.priority(),
                throughput: entry.rate as u64,
                cap: entry.throttle.cap(),
            })
            .collect()
    }

    /// Sets the cap of every job from the current estimate.
    fn apply(&self) {
        let caps = self.controller.caps(&self.samples());
        for (entry, cap) in self.jobs.values().zip(caps) {
            entry.throttle.set_cap(cap);
        }
    }
}

impl Default for Allocator {
    /// Creates an allocator with no jobs.
    fn default() -> Self {
        Self::new()
    }
}

impl Allocator {
    /// Creates an allocator with no jobs and no global limit.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                jobs: BTreeMap::new(),
                controller: Controller::new(),
                global: Throttle::new(Priority::Normal),
                last_tick: Instant::now(),
            })),
        }
    }

    /// Adds a job and returns its throttle.
    ///
    /// The cap is set before this returns, so a job that cannot be paced later, like
    /// a child process, can still start with the right limit.
    pub fn register(&self, id: i64, priority: Priority) -> Arc<Throttle> {
        let mut state = lock(&self.state);
        let throttle = Throttle::with_parent(priority, Some(Arc::clone(&state.global)));
        state.jobs.insert(
            id,
            Entry {
                throttle: Arc::clone(&throttle),
                last_bytes: 0,
                rate: 0.0,
            },
        );
        state.controller.reset();
        state.apply();
        throttle
    }

    /// Removes a job and redistributes its share.
    pub fn unregister(&self, id: i64) {
        let mut state = lock(&self.state);
        if state.jobs.remove(&id).is_some() {
            state.controller.reset();
            state.apply();
        }
    }

    /// Changes the priority of a job. Takes effect at once, not at the next tick.
    pub fn set_priority(&self, id: i64, priority: Priority) {
        let mut state = lock(&self.state);
        let Some(entry) = state.jobs.get(&id) else {
            return;
        };
        entry.throttle.set_priority(priority);
        state.controller.reset();
        state.apply();
    }

    /// Sets the limit for all jobs together, in bytes per second. `None` turns it off.
    ///
    /// Every read waits for one shared bucket, so the total holds whatever the jobs
    /// do, and the jobs split it as they read. The priority caps work inside it.
    pub fn set_global_limit(&self, limit: Option<u64>) {
        let mut state = lock(&self.state);
        state.global.set_cap(limit.filter(|&bytes| bytes > 0));
        state.controller.reset();
        state.apply();
    }

    /// Returns the limit for all jobs together, if one is set.
    #[must_use]
    pub fn global_limit(&self) -> Option<u64> {
        lock(&self.state).global.cap()
    }

    /// Measures every job and sets the caps.
    pub fn tick(&self, now: Instant) {
        let mut state = lock(&self.state);
        // A job that ended without a call to `unregister` is the only holder left.
        state
            .jobs
            .retain(|_, entry| Arc::strong_count(&entry.throttle) > 1);
        let seconds = now.saturating_duration_since(state.last_tick).as_secs_f64();
        state.last_tick = now;
        if seconds > 0.0 {
            for entry in state.jobs.values_mut() {
                let bytes = entry.throttle.bytes();
                let rate = bytes.saturating_sub(entry.last_bytes) as f64 / seconds;
                entry.last_bytes = bytes;
                entry.rate = SMOOTHING * rate + (1.0 - SMOOTHING) * entry.rate;
            }
        }
        let samples = state.samples();
        state.controller.observe(&samples);
        state.apply();
    }

    /// Runs [`Allocator::tick`] every 500 ms until the last clone of the allocator is dropped.
    pub fn spawn(&self, handle: &Handle) -> JoinHandle<()> {
        let weak: Weak<Mutex<State>> = Arc::downgrade(&self.state);
        handle.spawn(async move {
            let mut ticker = tokio::time::interval(ALLOCATOR_INTERVAL);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticker.tick().await;
                let Some(state) = weak.upgrade() else {
                    return;
                };
                Allocator { state }.tick(Instant::now());
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bandwidth::MIN_CAP;

    const MB: u64 = 1024 * 1024;

    #[test]
    fn the_allocator_caps_the_lower_job_at_once_and_follows_a_priority_change() {
        let allocator = Allocator::new();
        let high = allocator.register(1, Priority::High);
        let low = allocator.register(2, Priority::Low);
        let start = Instant::now();
        // Both jobs move 5 MB/s, so the capacity is known after one tick.
        for step in 1..=3u32 {
            high.count(5 * MB / 2);
            low.count(5 * MB / 2);
            allocator.tick(start + ALLOCATOR_INTERVAL * step);
        }
        assert_eq!(high.cap(), None);
        assert!(low.cap().is_some());

        allocator.set_priority(1, Priority::Low);
        allocator.set_priority(2, Priority::High);

        assert_eq!(low.cap(), None);
        assert!(high.cap().is_some());
    }

    #[test]
    fn a_new_job_is_capped_before_it_starts() {
        let allocator = Allocator::new();
        let high = allocator.register(1, Priority::High);
        let start = Instant::now();
        for step in 1..=3u32 {
            high.count(4 * MB);
            allocator.tick(start + ALLOCATOR_INTERVAL * step);
        }
        let low = allocator.register(2, Priority::Low);
        assert!(low.cap().is_some_and(|cap| cap > MIN_CAP));
    }

    #[test]
    fn the_global_limit_reaches_every_job_and_can_be_turned_off() {
        let allocator = Allocator::new();
        let a = allocator.register(1, Priority::Normal);
        let b = allocator.register(2, Priority::Normal);
        assert_eq!(a.effective_cap(), None);

        allocator.set_global_limit(Some(2 * MB));
        assert_eq!(allocator.global_limit(), Some(2 * MB));
        assert_eq!(a.effective_cap(), Some(2 * MB));
        assert_eq!(b.effective_cap(), Some(2 * MB));
        // A job that is capped lower keeps the lower speed.
        a.set_cap(Some(MB));
        assert_eq!(a.effective_cap(), Some(MB));

        allocator.set_global_limit(None);
        assert_eq!(b.effective_cap(), None);
        // A job registered later sees a limit that is set later.
        let c = allocator.register(3, Priority::Low);
        allocator.set_global_limit(Some(MB));
        assert_eq!(c.effective_cap(), Some(MB));
    }
}
