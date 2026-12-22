//! Bandwidth sharing between running downloads.
//!
//! Every running job owns a [`Throttle`]: a token bucket that its reads pass through,
//! plus a byte counter. The [`Allocator`] measures the counters every 500 ms and
//! sets the cap of each bucket. [`allocate`] holds the math and has no state.

mod allocator;
mod constants;
mod controller;
mod priority;
mod sync;
mod throttle;
mod types;

pub use constants::{ALLOCATOR_INTERVAL, MIN_CAP};
pub use priority::{allocate, is_large_gap, weight};
pub use types::{Allocator, JobSample, Throttle, TotalCounter};
