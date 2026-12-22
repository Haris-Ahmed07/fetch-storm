//! Lock helper shared by the throttle and the allocator.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Locks `mutex`, ignoring poison.
pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A poisoned lock only means another thread panicked, and the numbers are still usable.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
