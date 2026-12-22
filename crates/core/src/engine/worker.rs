//! Segment workers: fetch one byte range, write it to the part file and retry on failure.

use std::future::Future;
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{HeaderMap, CONTENT_RANGE, IF_RANGE, RANGE};
use reqwest::{Client, Response, StatusCode, Url};
use tokio::fs::{File, OpenOptions};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

use super::client::ensure_success;
use super::constants::{
    MAX_RETRIES, MAX_THROTTLED_WAITS, RETRY_BASE_DELAY, THROTTLED_BASE_DELAY, THROTTLED_MAX_DELAY,
};
use super::error::{io_error, EngineError};
use super::probe::pick_validator;
use super::range::{parse_content_range, range_header};
use super::segments::SharedProgress;
use super::types::Segment;
use crate::bandwidth::Throttle;

/// Everything a worker needs, shared by all workers of one download.
pub(super) struct WorkerContext {
    pub client: Client,
    pub url: Url,
    pub part_path: PathBuf,
    pub total_bytes: Option<u64>,
    /// Sent as `If-Range`, so a file that changed is not stitched together from two versions.
    pub validator: Option<String>,
    pub progress: Arc<SharedProgress>,
    /// More than one segment: every request must carry a `Range` header.
    pub multipart: bool,
    pub stop: CancellationToken,
    /// Every read passes through it, so the allocator can share the bandwidth.
    pub throttle: Arc<Throttle>,
}

/// Downloads one segment. Retries continue from the bytes already written.
///
/// The retry budget resets whenever an attempt made progress, so a slow link that
/// drops often can still finish, while a dead link fails after `MAX_RETRIES` attempts.
///
/// # Errors
///
/// Returns the last error when retries run out, or [`EngineError::Cancelled`] on cancel.
pub(super) async fn run_segment(
    context: Arc<WorkerContext>,
    index: usize,
) -> Result<(), EngineError> {
    let mut retries = 0;
    let mut throttled = 0;
    loop {
        let before = context.progress.segment(index).downloaded;
        // Only transient errors are retried; anything else ends the segment.
        let error = match fetch_segment(&context, index).await {
            Err(error) if error.is_retryable() => error,
            result => return result,
        };
        if context.progress.segment(index).downloaded > before {
            retries = 0;
            throttled = 0;
        }
        if matches!(error, EngineError::HttpStatus(429)) {
            if throttled >= MAX_THROTTLED_WAITS {
                return Err(error);
            }
            throttled += 1;
            or_cancelled(
                &context.stop,
                tokio::time::sleep(throttled_delay(throttled)),
            )
            .await?;
            continue;
        }
        if retries >= MAX_RETRIES {
            return Err(error);
        }
        retries += 1;
        backoff(&context.stop, retries).await?;
    }
}

/// Returns the wait before throttled retry `wait`: 0.25 s, 0.5 s, 1 s and so on, up to 8 s.
fn throttled_delay(wait: u32) -> Duration {
    THROTTLED_BASE_DELAY
        .saturating_mul(2u32.saturating_pow(wait.saturating_sub(1)))
        .min(THROTTLED_MAX_DELAY)
}

/// Sleeps for the exponential retry delay, ending early on cancel.
///
/// # Errors
///
/// Returns [`EngineError::Cancelled`] when `stop` fires first.
async fn backoff(stop: &CancellationToken, retry: u32) -> Result<(), EngineError> {
    let delay = RETRY_BASE_DELAY * 2u32.pow(retry - 1);
    or_cancelled(stop, tokio::time::sleep(delay)).await
}

/// Awaits `future`, or fails with [`EngineError::Cancelled`] when `stop` fires first.
///
/// # Errors
///
/// Returns [`EngineError::Cancelled`] when `stop` fires first.
async fn or_cancelled<T>(
    stop: &CancellationToken,
    future: impl Future<Output = T>,
) -> Result<T, EngineError> {
    tokio::select! {
        () = stop.cancelled() => Err(EngineError::Cancelled),
        value = future => Ok(value),
    }
}

/// Makes one request for the missing part of a segment and writes the body to the part file.
///
/// # Errors
///
/// Returns an error when the request, the reply check or the file write fails.
async fn fetch_segment(context: &WorkerContext, index: usize) -> Result<(), EngineError> {
    let segment = context.progress.segment(index);
    if segment.is_complete() {
        return Ok(());
    }
    let from = segment.next_offset();
    // A single fresh stream has no `Range` header, so servers without range support work.
    let ranged = context.multipart || from > 0;

    let mut request = context.client.get(context.url.clone());
    if ranged {
        request = request.header(RANGE, range_header(from, segment.end));
        if let Some(validator) = &context.validator {
            request = request.header(IF_RANGE, validator);
        }
    }
    let mut response = or_cancelled(&context.stop, request.send()).await??;
    check_response(&response, context, ranged, from, segment.end)?;

    let mut file = open_at(&context.part_path, from).await?;
    let copied = copy_body(&mut response, &mut file, context, index, segment).await;
    // Flush even after an error, so the counters never run ahead of the file.
    // A flush error wins: bytes that never reached the disk must not count as done.
    match file.flush().await {
        Err(error) => Err(io_error("flush the part file")(error)),
        Ok(()) => copied,
    }
}

/// Checks the status and `Content-Range` of a reply against the requested range.
///
/// # Errors
///
/// Returns an error when the status is a failure or the reply does not match the range.
fn check_response(
    response: &Response,
    context: &WorkerContext,
    ranged: bool,
    from: u64,
    end: Option<u64>,
) -> Result<(), EngineError> {
    ensure_success(response)?;
    let status = response.status();
    if !ranged {
        return Ok(());
    }
    if status == StatusCode::OK {
        return Err(full_reply_error(
            response.headers(),
            context.validator.as_deref(),
        ));
    }
    if status != StatusCode::PARTIAL_CONTENT {
        return Err(EngineError::RangeIgnored);
    }
    let value = response
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| EngineError::InvalidRange("missing Content-Range".to_owned()))?;
    let range = parse_content_range(value)
        .ok_or_else(|| EngineError::InvalidRange(format!("cannot read \"{value}\"")))?;
    if range.start != from {
        return Err(EngineError::InvalidRange(format!(
            "asked for byte {from}, got byte {}",
            range.start
        )));
    }
    if range
        .total
        .is_some_and(|total| context.total_bytes.is_some_and(|known| known != total))
    {
        return Err(EngineError::InvalidRange(
            "file size differs from the first reply".to_owned(),
        ));
    }
    if end.is_some_and(|end| range.end < end) {
        return Err(EngineError::InvalidRange(
            "reply ends before the requested range".to_owned(),
        ));
    }
    Ok(())
}

/// Explains a 200 reply to a range request. A changed validator means the file changed.
/// Otherwise the server does not support ranges.
fn full_reply_error(headers: &HeaderMap, sent_validator: Option<&str>) -> EngineError {
    match sent_validator {
        Some(sent) if pick_validator(headers).as_deref() != Some(sent) => EngineError::FileChanged,
        _ => EngineError::RangeIgnored,
    }
}

/// Opens the part file for writing at `offset`.
///
/// # Errors
///
/// Returns [`EngineError::Io`] when the file cannot be opened or seeked.
async fn open_at(path: &Path, offset: u64) -> Result<File, EngineError> {
    let mut file = OpenOptions::new()
        .write(true)
        .open(path)
        .await
        .map_err(io_error("open the part file"))?;
    file.seek(SeekFrom::Start(offset))
        .await
        .map_err(io_error("seek in the part file"))?;
    Ok(file)
}

/// Streams the reply body into the file, stopping at the end of the segment.
///
/// # Errors
///
/// Returns an error on a write failure, a cancel or a body that ends early.
async fn copy_body(
    response: &mut Response,
    file: &mut File,
    context: &WorkerContext,
    index: usize,
    segment: Segment,
) -> Result<(), EngineError> {
    let mut remaining = segment.remaining();
    while let Some(chunk) = or_cancelled(&context.stop, response.chunk()).await?? {
        // Some servers send more than asked; only the segment's own bytes are kept.
        let take = remaining.map_or(chunk.len(), |left| {
            chunk.len().min(usize::try_from(left).unwrap_or(usize::MAX))
        });
        file.write_all(&chunk[..take])
            .await
            .map_err(io_error("write the part file"))?;
        let written = take as u64;
        context.progress.add(index, written);
        // After the write, so a cancel never waits for the bucket with data in hand.
        or_cancelled(&context.stop, context.throttle.pace(written)).await?;
        if let Some(left) = remaining.as_mut() {
            *left -= written;
            if *left == 0 {
                return Ok(());
            }
        }
    }
    match remaining {
        Some(left) if left > 0 => Err(EngineError::ShortBody),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_for_a_busy_server_doubles_up_to_a_limit() {
        assert_eq!(throttled_delay(1), Duration::from_millis(250));
        assert_eq!(throttled_delay(2), Duration::from_millis(500));
        assert_eq!(throttled_delay(5), Duration::from_secs(4));
        assert_eq!(throttled_delay(6), THROTTLED_MAX_DELAY);
        assert_eq!(throttled_delay(u32::MAX), THROTTLED_MAX_DELAY);
    }
}
