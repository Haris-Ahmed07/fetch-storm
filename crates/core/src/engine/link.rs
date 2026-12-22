//! Link validation shared by every engine entry point.

use reqwest::Url;

use super::error::EngineError;

/// Parses `input` as a link and accepts only `http` and `https`.
///
/// # Errors
///
/// Returns an error when `input` is not a valid link or uses another scheme.
pub fn validate_url(input: &str) -> Result<Url, EngineError> {
    let url =
        Url::parse(input.trim()).map_err(|error| EngineError::InvalidUrl(error.to_string()))?;
    match url.scheme() {
        "http" | "https" => Ok(url),
        other => Err(EngineError::UnsupportedScheme(other.to_owned())),
    }
}
