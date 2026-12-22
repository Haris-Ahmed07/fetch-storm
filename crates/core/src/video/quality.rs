//! Video qualities: the choices offered for a video or a playlist and the default.

use std::collections::BTreeMap;

use super::constants::{DEFAULT_MAX_HEIGHT, NO_CODEC, PLAYLIST_HEIGHTS};
use super::types::{Quality, RawFormat};

/// Returns the qualities offered for a playlist, whose entries are not read one by one.
#[must_use]
pub fn playlist_qualities() -> Vec<Quality> {
    PLAYLIST_HEIGHTS
        .iter()
        .map(|&height| Quality { height, size: None })
        .collect()
}

/// Returns the best height up to 1080p. If every quality is higher, the lowest one.
#[must_use]
pub fn default_height(qualities: &[Quality]) -> Option<u32> {
    let heights = qualities.iter().map(|quality| quality.height);
    heights
        .clone()
        .filter(|&height| height <= DEFAULT_MAX_HEIGHT)
        .max()
        .or_else(|| heights.min())
}

/// Returns `true` when yt-dlp names a real codec.
fn has_codec(codec: Option<&str>) -> bool {
    codec.is_some_and(|name| name != NO_CODEC)
}

impl RawFormat {
    /// Returns `true` when the stream carries video.
    fn has_video(&self) -> bool {
        has_codec(self.vcodec.as_deref())
    }

    /// Returns `true` when the stream carries audio.
    pub(super) fn has_audio(&self) -> bool {
        has_codec(self.acodec.as_deref())
    }

    /// Returns the size in bytes, exact or approximate, when it is known.
    fn size(&self) -> Option<u64> {
        self.filesize
            .or(self.filesize_approx)
            .and_then(whole_number)
            .filter(|&size| size > 0)
    }

    /// Returns the frame height of a video stream.
    fn video_height(&self) -> Option<u32> {
        if !self.has_video() {
            return None;
        }
        let height = u32::try_from(self.height.and_then(whole_number)?).ok()?;
        (height > 0).then_some(height)
    }
}

/// Builds one quality per height, highest first. The size adds the best audio stream to
/// the largest video-only stream. A stream with sound already in it is used as is.
pub(super) fn qualities(formats: &[RawFormat]) -> Vec<Quality> {
    let best_audio = formats
        .iter()
        .filter(|format| !format.has_video() && format.has_audio())
        .filter_map(RawFormat::size)
        .max()
        .unwrap_or(0);
    let mut by_height: BTreeMap<u32, Vec<&RawFormat>> = BTreeMap::new();
    for format in formats {
        if let Some(height) = format.video_height() {
            by_height.entry(height).or_default().push(format);
        }
    }
    by_height
        .into_iter()
        .rev()
        .map(|(height, streams)| {
            let largest = |with_audio: bool| {
                streams
                    .iter()
                    .filter(|format| format.has_audio() == with_audio)
                    .filter_map(|format| format.size())
                    .max()
            };
            let separate = largest(false).map(|video| video + best_audio);
            Quality {
                height,
                size: separate.max(largest(true)),
            }
        })
        .collect()
}

/// Converts a float to bytes or a count. Negative, infinite and NaN values give `None`.
pub(super) fn whole_number(value: f64) -> Option<u64> {
    (value.is_finite() && value >= 0.0 && value <= u64::MAX as f64).then_some(value as u64)
}
