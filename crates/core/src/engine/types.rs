//! Public data types of the download engine.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::{Client, Url};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::checksum::Checksum;
use crate::store::Store;

/// An HTTP client plus the segment setting shared by all downloads it runs.
#[derive(Clone)]
pub struct Engine {
    pub(super) client: Client,
    pub(super) segment_count: usize,
}

/// One byte range of a download, with how much of it is already on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    /// First byte of the range.
    pub start: u64,
    /// Inclusive last byte. `None` means "until the stream ends".
    pub end: Option<u64>,
    /// Bytes of this range already on disk.
    pub downloaded: u64,
}

/// What the server reported about a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    /// URL after redirects.
    pub final_url: Url,
    /// Size in bytes, when the server reports it.
    pub total_bytes: Option<u64>,
    /// Whether the server serves byte ranges.
    pub accepts_ranges: bool,
    /// Already sanitized.
    pub file_name: String,
    /// Strong `ETag` or `Last-Modified`, sent as `If-Range` so a changed file is noticed.
    pub validator: Option<String>,
}

/// Everything needed to start or resume one download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadPlan {
    /// Address the bytes are fetched from.
    pub url: Url,
    /// Temporary file the data is written to.
    pub part_path: PathBuf,
    /// Where the file lands when the download completes.
    pub final_path: PathBuf,
    /// Size in bytes, when the server reports it.
    pub total_bytes: Option<u64>,
    /// Byte ranges to fetch, with the progress already saved for each.
    pub segments: Vec<Segment>,
    /// From the probe. Sent as `If-Range` on ranged requests.
    pub validator: Option<String>,
    /// Checked against the finished file by the job.
    pub checksum: Option<Checksum>,
}

/// A completed download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    /// Number of bytes written.
    pub bytes: u64,
    /// Can differ from the planned path if that name was taken in the meantime.
    pub final_path: PathBuf,
}

/// A snapshot of a running download.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressEvent {
    /// Bytes written so far, over all segments.
    pub downloaded_bytes: u64,
    /// Size in bytes, when known.
    pub total_bytes: Option<u64>,
    /// Recent speed in bytes per second.
    pub speed_bytes_per_sec: u64,
    /// Estimated seconds left. `None` while the speed or size is unknown.
    pub eta_secs: Option<u64>,
    /// Per-segment progress, saved so a resume continues at the right offsets.
    pub segments: Vec<Segment>,
    /// Saved with the segments, so a resume sends the right `If-Range`.
    pub validator: Option<String>,
    /// Set when the download had to restart from zero. Shown to the user.
    pub notice: Option<&'static str>,
    /// Connected peers. Only torrents report it.
    pub peers: Option<u32>,
}

/// How fast a server sent the first part of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeedTest {
    /// Bytes received.
    pub bytes: u64,
    /// Time spent receiving them.
    pub elapsed: Duration,
}

/// A new link that points at the same file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refreshed {
    /// The link as the user gave it, to store with the download.
    pub url: Url,
    /// Set when the match is weaker than usual. Show it to the user.
    pub warning: Option<&'static str>,
}

/// The store, shared between the UI and running jobs.
pub type SharedStore = Arc<Mutex<Store>>;

/// A started download. Events end when the task ends.
pub struct RunningJob {
    /// Progress snapshots, throttled to the report interval.
    pub events: mpsc::Receiver<ProgressEvent>,
    /// The task that drives the download and writes its outcome to the store.
    pub task: JoinHandle<()>,
}
