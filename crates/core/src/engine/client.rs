//! HTTP client construction and the redirect policy.

use reqwest::redirect::{Attempt, Policy};
use reqwest::{Client, Response, Url};

use super::constants::{CONNECT_TIMEOUT, MAX_REDIRECTS, READ_TIMEOUT};
use super::error::EngineError;

/// Builds the shared client with timeouts and the redirect policy applied.
///
/// # Errors
///
/// Returns [`EngineError::Network`] when the client cannot be built.
pub(crate) fn build_client() -> Result<Client, EngineError> {
    Ok(Client::builder()
        .user_agent(concat!("FetchStorm/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        .redirect(Policy::custom(follow_or_refuse))
        .build()?)
}

/// Fails with [`EngineError::HttpStatus`] unless the reply has a success status.
///
/// # Errors
///
/// Returns [`EngineError::HttpStatus`] with the status code of a failed reply.
pub(super) fn ensure_success(response: &Response) -> Result<(), EngineError> {
    let status = response.status();
    if status.is_success() {
        Ok(())
    } else {
        Err(EngineError::HttpStatus(status.as_u16()))
    }
}

/// Applies [`redirect_refusal`] to a pending redirect.
fn follow_or_refuse(attempt: Attempt<'_>) -> reqwest::redirect::Action {
    match redirect_refusal(attempt.previous(), attempt.url()) {
        Some(reason) => attempt.error(reason),
        None => attempt.follow(),
    }
}

/// Returns why a redirect must not be followed, or `None` when it is allowed.
fn redirect_refusal(previous: &[Url], next: &Url) -> Option<&'static str> {
    if previous.len() >= MAX_REDIRECTS {
        return Some("too many redirects");
    }
    // A redirect must never lead to another kind of link, such as `file:` or `ftp:`.
    if !matches!(next.scheme(), "http" | "https") {
        return Some("refused a redirect to a link that is not http or https");
    }
    // Moving from https to http would send the download in clear text.
    let downgrade =
        previous.last().is_some_and(|url| url.scheme() == "https") && next.scheme() == "http";
    downgrade.then_some("refused a redirect from https to http")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).expect("valid test url")
    }

    #[test]
    fn https_to_http_is_refused() {
        let previous = [url("https://example.com/a")];
        assert!(redirect_refusal(&previous, &url("http://example.com/b")).is_some());
        assert!(redirect_refusal(&previous, &url("https://other.example/b")).is_none());
    }

    #[test]
    fn redirects_to_other_schemes_are_refused() {
        let previous = [url("https://example.com/a")];
        for target in [
            "ftp://example.com/b",
            "file:///etc/passwd",
            "data:text/plain,x",
        ] {
            assert!(
                redirect_refusal(&previous, &url(target)).is_some(),
                "{target}"
            );
        }
    }

    #[test]
    fn http_to_https_is_allowed() {
        let previous = [url("http://example.com/a")];
        assert!(redirect_refusal(&previous, &url("https://example.com/b")).is_none());
    }

    #[test]
    fn long_redirect_chains_are_refused() {
        let previous: Vec<Url> = (0..MAX_REDIRECTS)
            .map(|_| url("http://example.com/"))
            .collect();
        assert!(redirect_refusal(&previous, &url("http://example.com/x")).is_some());
        assert!(
            redirect_refusal(&previous[..MAX_REDIRECTS - 1], &url("http://example.com/x"))
                .is_none()
        );
    }
}
