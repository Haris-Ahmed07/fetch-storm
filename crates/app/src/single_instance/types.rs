//! Types of the single-instance check.

use std::fs::File;

/// What trying to take the lock found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockState {
    /// This process now holds the lock.
    Acquired,
    /// Another process of this user holds it.
    Held,
    /// The lock could not be tried: no data folder, or the file failed.
    Unavailable,
}

/// What the launch does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Start as the one running app.
    RunAsFirst,
    /// Ask the running app to show its window, then exit.
    ForwardAndExit,
    /// Start anyway. A broken lock file must not stop the app from starting.
    RunUnguarded,
}

/// Keeps the lock for as long as it lives.
#[derive(Debug)]
pub struct InstanceGuard {
    pub(super) _lock: File,
}

/// What `main` does after the check.
#[derive(Debug)]
pub enum Startup {
    /// Open the window. The guard, if any, must live until the app ends.
    Run(Option<InstanceGuard>),
    /// Another app has the window. Exit with code 0.
    Exit,
}
