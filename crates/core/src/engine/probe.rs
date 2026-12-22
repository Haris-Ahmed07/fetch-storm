//! Reading link facts from the server with a `HEAD` request or a one byte ranged `GET`.

use reqwest::header::{
    HeaderMap, ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, ETAG,
    LAST_MODIFIED, RANGE,
};
use reqwest::{Client, StatusCode, Url};

use super::error::EngineError;
use super::filename::resolve_file_name;
use super::range::parse_content_range;
use super::types::Probe;

/// Tries `HEAD` first. If it fails or gives no length, asks for one byte with `GET`.
///
/// # Errors
///
/// Returns an error when the server cannot be reached or answers with a failure.
pub(super) async fn probe(client: &Client, url: Url) -> Result<Probe, EngineError> {
    match probe_with_head(client, &url).await {
        Ok(Some(found)) => Ok(found),
        Ok(None) | Err(_) => probe_with_range_get(client, &url).await,
    }
}

/// Sends a `HEAD` request. `None` means the reply cannot be trusted, so the caller falls back.
///
/// # Errors
///
/// Returns [`EngineError::Network`] when the request fails.
async fn probe_with_head(client: &Client, url: &Url) -> Result<Option<Probe>, EngineError> {
    let response = client.head(url.clone()).send().await?;
    if !response.status().is_success() {
        return Ok(None);
    }
    // Dynamic pages often answer `HEAD` with length 0, so let the ranged `GET` confirm a real empty file.
    let Some(total) = header_u64(response.headers(), &CONTENT_LENGTH).filter(|&n| n > 0) else {
        return Ok(None);
    };
    Ok(Some(Probe {
        accepts_ranges: advertises_bytes(response.headers()),
        total_bytes: Some(total),
        file_name: name_from(response.headers(), response.url()),
        validator: pick_validator(response.headers()),
        final_url: response.url().clone(),
    }))
}

/// Asks for byte 0 with a `GET` and reads the facts from the reply headers.
///
/// # Errors
///
/// Returns an error when the request fails or the status is a failure.
async fn probe_with_range_get(client: &Client, url: &Url) -> Result<Probe, EngineError> {
    let response = client
        .get(url.clone())
        .header(RANGE, "bytes=0-0")
        .send()
        .await?;
    let status = response.status();
    let headers = response.headers();
    let (total_bytes, accepts_ranges) = match status {
        StatusCode::PARTIAL_CONTENT => (total_from_content_range(headers), true),
        // Nothing can be served from an empty file, so byte 0 is out of range.
        StatusCode::RANGE_NOT_SATISFIABLE => (Some(0), false),
        status if status.is_success() => (header_u64(headers, &CONTENT_LENGTH), false),
        status => return Err(EngineError::HttpStatus(status.as_u16())),
    };
    // The response is dropped without reading the body, which closes the connection.
    Ok(Probe {
        accepts_ranges,
        total_bytes,
        file_name: name_from(headers, response.url()),
        validator: pick_validator(headers),
        final_url: response.url().clone(),
    })
}

/// Reads the file size from a `Content-Range` header.
fn total_from_content_range(headers: &HeaderMap) -> Option<u64> {
    header_str(headers, &CONTENT_RANGE)
        .and_then(parse_content_range)
        .and_then(|range| range.total)
}

/// Returns `true` when `Accept-Ranges` lists `bytes`.
fn advertises_bytes(headers: &HeaderMap) -> bool {
    header_str(headers, &ACCEPT_RANGES)
        .is_some_and(|value| value.to_ascii_lowercase().contains("bytes"))
}

/// Picks the `If-Range` validator. It needs a strong `ETag`, so a weak one falls back to `Last-Modified`.
pub(super) fn pick_validator(headers: &HeaderMap) -> Option<String> {
    let etag = header_str(headers, &ETAG).filter(|tag| !tag.starts_with("W/"));
    etag.or_else(|| header_str(headers, &LAST_MODIFIED))
        .map(str::to_owned)
}

/// Picks the file name from the `Content-Disposition` header, then the final URL.
fn name_from(headers: &HeaderMap, url: &Url) -> String {
    resolve_file_name(header_str(headers, &CONTENT_DISPOSITION), url)
}

/// Returns a header value as text, or `None` when it is missing or not text.
fn header_str<'a>(headers: &'a HeaderMap, name: &reqwest::header::HeaderName) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

/// Parses a header as a number. `Response::content_length` is 0 for `HEAD` replies, so it is not used.
fn header_u64(headers: &HeaderMap, name: &reqwest::header::HeaderName) -> Option<u64> {
    header_str(headers, name)?.trim().parse().ok()
}
