//! Diagnostics printed to stderr for failures the user does not need to see.

use std::sync::atomic::{AtomicBool, Ordering};

/// Prints a warning the first time only. A broken feature, such as a missing
/// tray library, would repeat it on every try and flood the log.
pub fn warn_once(printed: &AtomicBool, message: &str) {
    if !printed.swap(true, Ordering::Relaxed) {
        eprintln!("fetchstorm: {message}");
    }
}
