//! Learns the total capacity and raises the caps when they cost throughput.

use super::constants::{
    BOOST_DECAY, BOOST_STEP, CAPACITY_FALL, CAPACITY_RISE, DROP_RATIO, DROP_TICKS, MAX_BOOST,
    SATURATED, SETTLE_TICKS,
};
use super::priority::allocate;
use super::types::{Controller, JobSample};
use crate::model::Priority;

impl Controller {
    /// Creates a controller with no capacity estimate yet.
    pub(super) const fn new() -> Self {
        Self {
            capacity: 0.0,
            boost: 1.0,
            low_ticks: 0,
            settle: 0,
        }
    }

    /// Learns from one measurement. If the caps made the total drop, raises them,
    /// because the high priority jobs cannot use what the caps took away.
    pub(super) fn observe(&mut self, jobs: &[JobSample]) {
        let total: f64 = jobs.iter().map(|job| job.throughput as f64).sum();
        self.capacity = if self.capacity == 0.0 {
            total
        } else if total > self.capacity {
            // A job that was held back can empty its socket buffers in one tick. That
            // burst is not the speed of the site, so a higher total counts only in part.
            self.capacity + (total - self.capacity) * CAPACITY_RISE
        } else {
            self.capacity + (total - self.capacity) * CAPACITY_FALL
        };
        // Caps bind when a capped job moves nearly all its cap.
        let caps_bind = jobs.iter().any(|job| {
            job.cap
                .is_some_and(|cap| job.throughput as f64 >= cap as f64 * SATURATED)
        });
        if self.settle > 0 {
            self.settle -= 1;
            self.low_ticks = 0;
        } else if caps_bind && total < self.capacity * DROP_RATIO {
            self.low_ticks += 1;
        } else {
            self.low_ticks = 0;
        }
        self.boost = if self.low_ticks >= DROP_TICKS {
            (self.boost * BOOST_STEP).min(MAX_BOOST)
        } else {
            (self.boost * BOOST_DECAY).max(1.0)
        };
    }

    /// Restarts the boost and waits [`SETTLE_TICKS`] after a change in jobs or limits.
    pub(super) fn reset(&mut self) {
        self.boost = 1.0;
        self.low_ticks = 0;
        self.settle = SETTLE_TICKS;
    }

    /// Returns the caps for `jobs` from the capacity estimate and the boost.
    pub(super) fn caps(&self, jobs: &[JobSample]) -> Vec<Option<u64>> {
        let priorities: Vec<Priority> = jobs.iter().map(|job| job.priority).collect();
        allocate(&priorities, (self.capacity * self.boost) as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;

    fn job(priority: Priority, throughput: u64, cap: Option<u64>) -> JobSample {
        JobSample {
            priority,
            throughput,
            cap,
        }
    }

    #[test]
    fn the_caps_rise_when_the_total_drops_for_three_ticks() {
        let mut controller = Controller::new();
        let free = [
            job(Priority::High, 5 * MB, None),
            job(Priority::Low, 5 * MB, None),
        ];
        controller.observe(&free);
        // The low job is capped and the total fell, because high cannot use the room.
        let capped = [
            job(Priority::High, MB / 2, None),
            job(Priority::Low, MB / 2, Some(MB / 2)),
        ];
        controller.observe(&capped);
        controller.observe(&capped);
        assert_eq!(controller.boost, 1.0, "two slow ticks are ignored");
        controller.observe(&capped);
        assert!(controller.boost > 1.0);
        let raised = controller.caps(&capped)[1].expect("cap");
        assert!(raised > MB);
    }

    #[test]
    fn a_one_tick_burst_barely_moves_the_capacity_estimate() {
        let mut controller = Controller::new();
        let steady = [
            job(Priority::High, 5 * MB, None),
            job(Priority::Low, MB, None),
        ];
        for _ in 0..3 {
            controller.observe(&steady);
        }
        let burst = [
            job(Priority::High, 14 * MB, None),
            job(Priority::Low, MB, None),
        ];
        controller.observe(&burst);
        assert!(
            controller.capacity < 9.0 * MB as f64,
            "{}",
            controller.capacity
        );
        assert!(controller.capacity > 6.0 * MB as f64);
    }

    #[test]
    fn the_caps_stay_when_the_total_holds() {
        let mut controller = Controller::new();
        let free = [
            job(Priority::High, 5 * MB, None),
            job(Priority::Low, 5 * MB, None),
        ];
        controller.observe(&free);
        let shared = [
            job(Priority::High, 9 * MB, None),
            job(Priority::Low, MB, Some(MB)),
        ];
        for _ in 0..5 {
            controller.observe(&shared);
        }
        assert_eq!(controller.boost, 1.0);
    }

    #[test]
    fn a_change_gives_the_jobs_a_moment_before_the_total_counts() {
        let mut controller = Controller::new();
        let free = [
            job(Priority::High, 5 * MB, None),
            job(Priority::Low, 5 * MB, None),
        ];
        controller.observe(&free);
        controller.reset();
        let slow = [
            job(Priority::High, MB, None),
            job(Priority::Low, MB, Some(MB)),
        ];
        for _ in 0..SETTLE_TICKS {
            controller.observe(&slow);
        }
        assert_eq!(controller.boost, 1.0);
    }
}
