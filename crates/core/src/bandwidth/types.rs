//! Data types of the bandwidth allocator.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, AtomicU8};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::model::Priority;

/// A token bucket. Negative tokens are a debt the reader waits out.
pub(super) struct Bucket {
    pub(super) tokens: f64,
    pub(super) last: Instant,
}

/// The token bucket and byte counter of one running job.
///
/// A cap of 0 means no limit. The bucket lets a read go through and then makes the
/// reader wait for the bytes it took, so one oversized chunk never blocks forever.
pub struct Throttle {
    /// Bucket of the limit for all jobs. Reads wait for it too.
    pub(super) parent: Option<Arc<Throttle>>,
    pub(super) priority: AtomicU8,
    pub(super) cap: AtomicU64,
    pub(super) bytes: AtomicU64,
    pub(super) bucket: Mutex<Bucket>,
}

/// Turns the running totals of a job that cannot be paced into counted bytes.
///
/// A total can start again from zero, for example when a child process moves on
/// to its next file, so a smaller total counts in full.
#[derive(Debug, Default)]
pub struct TotalCounter {
    pub(super) last: Option<u64>,
}

/// What the allocator knows about one running job.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JobSample {
    /// Priority of the job.
    pub priority: Priority,
    /// Measured bytes per second.
    pub throughput: u64,
    /// The cap in force now.
    pub cap: Option<u64>,
}

/// The state that lives between two ticks of the allocator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Controller {
    /// The best total throughput seen lately, in bytes per second.
    pub(super) capacity: f64,
    /// Raises the shares of the lower jobs when the total fell because of the caps.
    pub(super) boost: f64,
    /// Consecutive ticks the total counted as dropped.
    pub(super) low_ticks: u32,
    /// Ticks to wait after a change before the total counts, because a job that was
    /// just freed needs a moment to speed up.
    pub(super) settle: u32,
}

/// A registered job and its measured rate.
pub(super) struct Entry {
    pub(super) throttle: Arc<Throttle>,
    pub(super) last_bytes: u64,
    /// Smoothed bytes per second.
    pub(super) rate: f64,
}

/// The state of an [`Allocator`] behind its lock.
pub(super) struct State {
    pub(super) jobs: BTreeMap<i64, Entry>,
    pub(super) controller: Controller,
    /// Throttle whose bucket holds the limit for all jobs together.
    pub(super) global: Arc<Throttle>,
    pub(super) last_tick: Instant,
}

/// Measures the running jobs and keeps their caps right. Cheap to clone.
#[derive(Clone)]
pub struct Allocator {
    pub(super) state: Arc<Mutex<State>>,
}
