//! Multi-part HTTP download engine.
//!
//! [`Engine::probe`] reads link facts, [`Engine::prepare`] picks a safe file name and
//! segments, and [`Engine::download`] runs the plan. [`spawn_job`] adds store updates.

mod api;
pub(crate) mod client;
mod constants;
mod download;
mod error;
mod filename;
mod job;
mod link;
mod page;
mod probe;
mod progress;
mod range;
mod refresh;
mod reserve;
mod segments;
mod speed;
#[cfg(test)]
mod tests;
mod types;
mod worker;

pub use constants::{
    DEFAULT_SEGMENTS, MAX_PAGE_BYTES, MAX_SEGMENTS, MIN_SEGMENTS, MIN_SPLIT_BYTES,
    NO_VALIDATOR_WARNING, PAGE_TIMEOUT,
};
pub use error::EngineError;
pub(crate) use job::store_call;
pub use job::{lock_store, spawn_job};
pub use link::validate_url;
pub use page::extract_links;
pub use reserve::part_path;
pub use segments::plan_segments;
pub use types::{
    DownloadPlan, Engine, Finished, Probe, ProgressEvent, Refreshed, RunningJob, Segment,
    SharedStore, SpeedTest,
};
