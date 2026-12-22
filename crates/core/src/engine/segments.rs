//! Byte ranges of a download and the live counters shared by its workers.

use std::sync::atomic::{AtomicU64, Ordering};

use super::constants::MIN_SPLIT_BYTES;
use super::types::Segment;

impl Segment {
    /// Returns the offset of the next byte to fetch.
    #[must_use]
    pub fn next_offset(&self) -> u64 {
        self.start + self.downloaded
    }

    /// Returns the bytes still missing, if the end is known.
    #[must_use]
    pub fn remaining(&self) -> Option<u64> {
        self.end
            .map(|end| (end + 1).saturating_sub(self.next_offset()))
    }

    /// Returns `true` when every byte of the range is on disk.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.remaining() == Some(0)
    }
}

/// Splits a download into equal ranges, or keeps one stream when splitting is unsafe or pointless.
#[must_use]
pub fn plan_segments(total: Option<u64>, accepts_ranges: bool, wanted: usize) -> Vec<Segment> {
    match total {
        Some(total) if accepts_ranges && wanted > 1 && total >= MIN_SPLIT_BYTES => {
            split_evenly(total, wanted as u64)
        }
        _ => vec![single_segment(total)],
    }
}

/// Returns one segment that covers the whole file, or the whole stream when the size is unknown.
pub(super) fn single_segment(total: Option<u64>) -> Segment {
    Segment {
        start: 0,
        end: total.and_then(|total| total.checked_sub(1)),
        downloaded: 0,
    }
}

/// Splits `total` bytes into at most `count` contiguous ranges of equal size.
fn split_evenly(total: u64, count: u64) -> Vec<Segment> {
    let size = total.div_ceil(count);
    (0..count)
        .map(|index| index * size)
        .take_while(|&start| start < total)
        .map(|start| Segment {
            start,
            end: Some((start + size).min(total) - 1),
            downloaded: 0,
        })
        .collect()
}

/// Live byte counters shared by the workers and the progress reporter.
pub(super) struct SharedProgress {
    segments: Vec<SharedSegment>,
}

/// The counter of one segment, safe to update from a worker task.
struct SharedSegment {
    start: u64,
    end: Option<u64>,
    downloaded: AtomicU64,
}

impl SharedProgress {
    /// Starts counters from the saved state of `segments`.
    pub fn new(segments: &[Segment]) -> Self {
        Self {
            segments: segments
                .iter()
                .map(|s| SharedSegment {
                    start: s.start,
                    end: s.end,
                    downloaded: AtomicU64::new(s.downloaded),
                })
                .collect(),
        }
    }

    /// Adds `bytes` to the counter of segment `index`.
    pub fn add(&self, index: usize, bytes: u64) {
        self.segments[index]
            .downloaded
            .fetch_add(bytes, Ordering::Relaxed);
    }

    /// Returns the current state of segment `index`.
    pub fn segment(&self, index: usize) -> Segment {
        snapshot_of(&self.segments[index])
    }

    /// Returns the current state of every segment.
    pub fn snapshot(&self) -> Vec<Segment> {
        self.segments.iter().map(snapshot_of).collect()
    }

    /// Returns the bytes written over all segments.
    pub fn downloaded_total(&self) -> u64 {
        self.segments
            .iter()
            .map(|s| s.downloaded.load(Ordering::Relaxed))
            .sum()
    }
}

/// Copies the live counter of `segment` into a plain [`Segment`].
fn snapshot_of(segment: &SharedSegment) -> Segment {
    Segment {
        start: segment.start,
        end: segment.end,
        downloaded: segment.downloaded.load(Ordering::Relaxed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_without_gaps_or_overlap() {
        let total = 10 * 1024 * 1024 + 3;
        let segments = plan_segments(Some(total), true, 8);
        assert_eq!(segments.len(), 8);
        assert_eq!(segments[0].start, 0);
        for pair in segments.windows(2) {
            assert_eq!(pair[0].end.map(|e| e + 1), Some(pair[1].start));
        }
        assert_eq!(segments.last().and_then(|s| s.end), Some(total - 1));
    }

    #[test]
    fn keeps_one_stream_when_splitting_is_not_possible() {
        let big = 10 * MIN_SPLIT_BYTES;
        assert_eq!(plan_segments(Some(big), false, 8).len(), 1);
        assert_eq!(plan_segments(Some(MIN_SPLIT_BYTES - 1), true, 8).len(), 1);
        assert_eq!(plan_segments(None, true, 8).len(), 1);
        assert_eq!(plan_segments(Some(big), true, 1).len(), 1);
        assert_eq!(
            plan_segments(Some(0), true, 8),
            vec![single_segment(Some(0))]
        );
        assert_eq!(single_segment(Some(0)).end, None);
    }

    #[test]
    fn segment_math_handles_resume_offsets() {
        let segment = Segment {
            start: 100,
            end: Some(199),
            downloaded: 40,
        };
        assert_eq!(segment.next_offset(), 140);
        assert_eq!(segment.remaining(), Some(60));
        assert!(!segment.is_complete());
        assert!(Segment {
            downloaded: 100,
            ..segment
        }
        .is_complete());
    }

    #[test]
    fn shared_progress_sums_all_segments() {
        let progress = SharedProgress::new(&plan_segments(Some(4 * MIN_SPLIT_BYTES), true, 4));
        progress.add(0, 10);
        progress.add(3, 5);
        assert_eq!(progress.downloaded_total(), 15);
        assert_eq!(progress.segment(0).downloaded, 10);
        assert_eq!(progress.snapshot().len(), 4);
    }
}
