//! Looks for a newer `FetchStorm` release on GitHub. It never downloads a binary.

use std::time::Duration;

use semver::Version;
use serde::Deserialize;
use thiserror::Error;

use crate::engine::client::build_client;
use crate::engine::EngineError;

/// GitHub API address of the latest release.
pub const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/Haris-Ahmed07/fetch-storm/releases/latest";
/// Version of the running app, from `Cargo.toml`.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// The shortest wait between two update checks, in seconds.
pub const CHECK_INTERVAL_SECS: i64 = 24 * 60 * 60;
/// The page is opened in the user's browser, so only a web link may pass.
const PAGE_SCHEME: &str = "https://";

/// Why an update check failed.
#[derive(Debug, Error)]
pub enum UpdateError {
    /// The HTTP client could not be built.
    #[error("cannot build the HTTP client: {0}")]
    Client(#[from] EngineError),
    /// The request failed or timed out.
    #[error("network error: {0}")]
    Network(#[from] reqwest::Error),
    /// GitHub answered with a non-success status.
    #[error("GitHub replied with status {0}")]
    Status(u16),
    /// The reply body is not a usable release.
    #[error("the release reply is not valid: {0}")]
    Parse(String),
}

/// A release on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// The release page, to open in the browser.
    pub page_url: String,
}

#[derive(Debug, Deserialize)]
struct ReleaseReply {
    tag_name: String,
    html_url: String,
}

/// Parses a tag such as `v1.2.3` or `1.2.3`.
///
/// # Errors
///
/// Returns the `semver` error when the text is not a full version.
pub fn parse_tag(tag: &str) -> Result<Version, semver::Error> {
    let trimmed = tag.trim();
    let bare = trimmed.strip_prefix(['v', 'V']).unwrap_or(trimmed);
    Version::parse(bare)
}

/// Parses the body of the "latest release" reply.
///
/// # Errors
///
/// Returns [`UpdateError::Parse`] when the JSON, the tag or the page link is invalid.
pub fn parse_release(body: &[u8]) -> Result<Release, UpdateError> {
    let reply: ReleaseReply =
        serde_json::from_slice(body).map_err(|e| UpdateError::Parse(e.to_string()))?;
    // The link is opened in a browser, so only https passes (checked below).
    let version = parse_tag(&reply.tag_name)
        .map_err(|e| UpdateError::Parse(format!("tag {}: {e}", reply.tag_name)))?;
    if !reply.html_url.starts_with(PAGE_SCHEME) {
        return Err(UpdateError::Parse(
            "the release link is not https".to_owned(),
        ));
    }
    Ok(Release {
        version,
        page_url: reply.html_url,
    })
}

/// Returns `true` when `release` is newer than `current`.
#[must_use]
pub fn is_newer(release: &Version, current: &Version) -> bool {
    release > current
}

/// Returns `true` when the last check is old enough for a new one.
///
/// A clock that moved back counts as due, so a wrong clock cannot block checks
/// for good. Both times are Unix seconds.
#[must_use]
pub fn check_due(last_checked: Option<i64>, now: i64) -> bool {
    last_checked.is_none_or(|last| last > now || now - last >= CHECK_INTERVAL_SECS)
}

/// Asks GitHub for the latest release at `url`.
///
/// The request carries no user data, only the User-Agent of the client.
///
/// # Errors
///
/// Returns [`UpdateError`] on a client, network, status or parse failure.
pub async fn fetch_latest(url: &str) -> Result<Release, UpdateError> {
    let response = build_client()?
        .get(url)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await?;
    let status = response.status();
    if !status.is_success() {
        return Err(UpdateError::Status(status.as_u16()));
    }
    parse_release(&response.bytes().await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{header, HeaderMap, StatusCode};
    use axum::routing::get;
    use axum::Router;
    use tokio::net::TcpListener;

    fn v(text: &str) -> Version {
        Version::parse(text).expect("valid version")
    }

    #[test]
    fn tags_are_read_with_or_without_v() {
        assert_eq!(parse_tag("v1.2.3").expect("tag"), v("1.2.3"));
        assert_eq!(parse_tag("1.2.3").expect("tag"), v("1.2.3"));
        assert_eq!(parse_tag(" V0.10.0 ").expect("tag"), v("0.10.0"));
        assert!(parse_tag("latest").is_err());
        assert!(parse_tag("v1.2").is_err());
    }

    #[test]
    fn versions_compare_by_semver_not_by_text() {
        assert!(is_newer(&v("0.10.0"), &v("0.9.0")));
        assert!(is_newer(&v("1.0.0"), &v("1.0.0-beta.1")));
        assert!(!is_newer(&v("1.0.0"), &v("1.0.0")));
        assert!(!is_newer(&v("0.1.0"), &v("0.2.0")));
    }

    #[test]
    fn a_release_reply_is_parsed() {
        let body = br#"{"tag_name":"v1.2.3","html_url":"https://github.com/o/r/releases/tag/v1.2.3","draft":false}"#;
        let release = parse_release(body).expect("parse");
        assert_eq!(release.version, v("1.2.3"));
        assert_eq!(
            release.page_url,
            "https://github.com/o/r/releases/tag/v1.2.3"
        );
    }

    #[test]
    fn bad_replies_are_refused() {
        assert!(parse_release(b"not json").is_err());
        assert!(parse_release(br#"{"message":"Not Found"}"#).is_err());
        assert!(parse_release(br#"{"tag_name":"nightly","html_url":"https://x.y/z"}"#).is_err());
        assert!(
            parse_release(br#"{"tag_name":"v1.0.0","html_url":"file:///etc/passwd"}"#).is_err()
        );
    }

    #[test]
    fn a_check_is_due_once_a_day() {
        let now = 1_000_000;
        assert!(check_due(None, now));
        assert!(!check_due(Some(now - CHECK_INTERVAL_SECS + 1), now));
        assert!(check_due(Some(now - CHECK_INTERVAL_SECS), now));
        assert!(check_due(Some(now + 5), now));
    }

    async fn serve(app: Router) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let address = listener.local_addr().expect("address");
        tokio::spawn(async move {
            drop(axum::serve(listener, app).await);
        });
        format!("http://{address}/latest")
    }

    #[tokio::test]
    async fn fetch_reads_the_release_and_sends_the_user_agent() {
        let app = Router::new().route(
            "/latest",
            get(|headers: HeaderMap| async move {
                let agent = headers
                    .get(header::USER_AGENT)
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or_default()
                    .to_owned();
                let body =
                    format!(r#"{{"tag_name":"v9.9.9","html_url":"https://example.com/{agent}"}}"#);
                ([(header::CONTENT_TYPE, "application/json")], body)
            }),
        );
        let release = fetch_latest(&serve(app).await).await.expect("fetch");
        assert_eq!(release.version, v("9.9.9"));
        assert_eq!(
            release.page_url,
            format!("https://example.com/FetchStorm/{CURRENT_VERSION}")
        );
    }

    #[tokio::test]
    async fn a_404_and_a_rate_limit_are_errors() {
        for status in [StatusCode::NOT_FOUND, StatusCode::FORBIDDEN] {
            let app = Router::new().route("/latest", get(move || async move { status }));
            let error = fetch_latest(&serve(app).await).await.expect_err("error");
            assert!(matches!(error, UpdateError::Status(code) if code == status.as_u16()));
        }
    }

    #[tokio::test]
    async fn garbage_and_a_closed_port_are_errors() {
        let app = Router::new().route("/latest", get(|| async { "<html>oops</html>" }));
        assert!(matches!(
            fetch_latest(&serve(app).await).await,
            Err(UpdateError::Parse(_))
        ));

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let address = listener.local_addr().expect("address");
        drop(listener);
        assert!(matches!(
            fetch_latest(&format!("http://{address}/latest")).await,
            Err(UpdateError::Network(_))
        ));
    }
}
