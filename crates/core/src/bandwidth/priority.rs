//! Priority weights and the split of a bandwidth budget between jobs.

use super::constants::{LARGE_GAP, MIN_CAP};
use crate::model::Priority;

/// Returns how many shares a priority gets of the bandwidth that running jobs divide.
#[must_use]
pub fn weight(priority: Priority) -> u64 {
    match priority {
        Priority::High => 6,
        Priority::Normal => 3,
        Priority::Low => 1,
    }
}

/// Returns `true` for `High` against `Low`, in either order.
#[must_use]
pub fn is_large_gap(a: Priority, b: Priority) -> bool {
    (a, b) == LARGE_GAP || (b, a) == LARGE_GAP
}

/// Divides `budget` bytes per second between the jobs by priority weight.
///
/// Returns one cap per job, in the order of `priorities`.
///
/// The highest priority jobs get no cap, so they take whatever the lower ones
/// leave. Without different priorities nothing needs a cap, and an unknown budget
/// (0) sets none either.
#[must_use]
pub fn allocate(priorities: &[Priority], budget: u64) -> Vec<Option<u64>> {
    let Some(top) = priorities.iter().copied().min() else {
        return Vec::new();
    };
    if budget == 0 || priorities.iter().all(|&priority| priority == top) {
        return vec![None; priorities.len()];
    }
    let weights: u64 = priorities.iter().map(|&p| weight(p)).sum();
    priorities
        .iter()
        .map(|&priority| {
            if priority == top {
                return None;
            }
            let share = (budget as u128 * weight(priority) as u128 / weights as u128) as u64;
            // The floor keeps a job moving, so it can be measured and finishes some day.
            Some(share.max(MIN_CAP.min(budget)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;

    #[test]
    fn equal_priorities_need_no_cap() {
        let same = [Priority::Normal; 2];
        assert_eq!(allocate(&same, 10 * MB), [None, None]);
        assert!(allocate(&[], 10 * MB).is_empty());
    }

    #[test]
    fn lower_priorities_get_caps_by_weight_and_the_top_stays_free() {
        let caps = allocate(&[Priority::High, Priority::Normal, Priority::Low], 10 * MB);
        assert_eq!(caps, [None, Some(3 * MB), Some(MB)]);
    }

    #[test]
    fn the_order_of_the_jobs_does_not_matter() {
        let caps = allocate(&[Priority::Low, Priority::High], 7 * MB);
        assert_eq!(caps, [Some(MB), None]);
    }

    #[test]
    fn caps_never_go_below_the_floor_and_an_unknown_budget_sets_none() {
        let mixed = [Priority::High, Priority::Low];
        assert_eq!(allocate(&mixed, 70_000), [None, Some(MIN_CAP)]);
        // A budget lower than the floor still wins.
        assert_eq!(allocate(&mixed, 1000)[1], Some(1000));
        assert_eq!(allocate(&mixed, 0), [None, None]);
    }

    #[test]
    fn weights_and_gaps() {
        assert_eq!(weight(Priority::High), 6);
        assert_eq!(weight(Priority::Normal), 3);
        assert_eq!(weight(Priority::Low), 1);
        assert!(is_large_gap(Priority::High, Priority::Low));
        assert!(is_large_gap(Priority::Low, Priority::High));
        assert!(!is_large_gap(Priority::Normal, Priority::Low));
    }
}
