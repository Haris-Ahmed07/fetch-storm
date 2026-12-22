//! Timing and tuning values of the bandwidth allocator.

use std::time::Duration;

use crate::model::Priority;

/// How often the `Allocator` measures and sets caps.
pub const ALLOCATOR_INTERVAL: Duration = Duration::from_millis(500);
/// Lowest cap in bytes per second. A cap never goes below this, so a low priority job still moves and can be measured.
pub const MIN_CAP: u64 = 16 * 1024;
/// How often a waiting reader looks at the cap again.
pub(super) const RECHECK: Duration = Duration::from_millis(100);
/// A bucket holds at most this much time worth of tokens.
pub(super) const BURST_SECS: f64 = 0.25;
/// The share of a fall in the total that moves the capacity estimate in one tick.
/// It is slow, because a network is noisy and a dip of a second is not a new speed.
pub(super) const CAPACITY_FALL: f64 = 0.1;
/// The share of a rise in the total that moves the capacity estimate in one tick.
pub(super) const CAPACITY_RISE: f64 = 0.25;
/// A capped job that moves at least this share of its cap presses against it.
pub(super) const SATURATED: f64 = 0.85;
/// The total counts as dropped when it falls under this share of the capacity.
pub(super) const DROP_RATIO: f64 = 0.6;
/// Ticks of a dropped total before the caps are raised, to ignore one slow tick.
pub(super) const DROP_TICKS: u32 = 3;
/// Ticks the total is ignored after a change. See `Controller::settle`.
pub(super) const SETTLE_TICKS: u32 = 12;
/// Factor the boost grows by on each tick of a dropped total.
pub(super) const BOOST_STEP: f64 = 1.25;
/// Factor the boost shrinks by on each tick of a healthy total.
pub(super) const BOOST_DECAY: f64 = 0.9;
/// Highest factor the caps are raised by.
pub(super) const MAX_BOOST: f64 = 64.0;
/// Weight of the newest sample in the smoothed throughput.
pub(super) const SMOOTHING: f64 = 0.6;
/// Two priorities this far apart are worth restarting a video job for.
pub(super) const LARGE_GAP: (Priority, Priority) = (Priority::High, Priority::Low);
