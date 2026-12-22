//! Constants shared by more than one module of the crate.

use std::time::Duration;

/// How often a running job writes its progress to the store.
pub(crate) const STORE_INTERVAL: Duration = Duration::from_secs(2);
/// Size of the queue that carries progress events from a job to the app.
pub(crate) const EVENT_QUEUE: usize = 64;
