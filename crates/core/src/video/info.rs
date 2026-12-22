//! Reading what yt-dlp knows about a link, by running `yt-dlp -J`.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use super::constants::{COOKIE_FAILURES, INFO_TIMEOUT, MAX_ERROR_CHARS, YT_DLP};
use super::parse::parse_info;
use super::process::tool_command;
use super::types::MediaInfo;
use crate::engine::{validate_url, EngineError};
use crate::model::CookieBrowser;

/// Runs `yt-dlp -J` for a link. The reply can be big for a playlist.
/// With a browser, yt-dlp reads that browser's saved login, so private and
/// age-restricted videos can be read.
///
/// # Errors
///
/// Returns an `EngineError` when the link is invalid, yt-dlp is missing, fails
/// or times out, or its output cannot be read.
pub async fn fetch_info(
    yt_dlp: &Path,
    url: &str,
    browser: Option<CookieBrowser>,
) -> Result<MediaInfo, EngineError> {
    fetch_info_within(yt_dlp, url, browser, INFO_TIMEOUT).await
}

/// Runs `yt-dlp -J` and gives up after `timeout`.
///
/// # Errors
///
/// Returns an `EngineError` when the link is invalid, yt-dlp is missing, fails
/// or times out, or its output cannot be read.
pub(super) async fn fetch_info_within(
    yt_dlp: &Path,
    url: &str,
    browser: Option<CookieBrowser>,
    timeout: Duration,
) -> Result<MediaInfo, EngineError> {
    // Reject links that are not http or https before any process starts.
    validate_url(url)?;
    let url = channel_videos_url(url);
    let mut command = tool_command(yt_dlp);
    // `--` keeps a link that starts with a dash from being read as an option.
    // `--no-playlist` makes a watch link with `&list=` (often an endless Mix) mean
    // the one video. A `/playlist?list=` link is still read as a playlist.
    command.args(["-J", "--no-warnings", "--flat-playlist", "--no-playlist"]);
    if let Some(browser) = browser {
        command.args(["--cookies-from-browser", browser.as_str()]);
    }
    command
        .arg("--")
        .arg(&url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Dropping the future on timeout kills the child (`kill_on_drop`).
    // Run the tool to the end and map each way it can fail.
    let output = match tokio::time::timeout(timeout, command.output()).await {
        Err(_) => {
            return Err(EngineError::ToolTimeout {
                tool: YT_DLP,
                seconds: timeout.as_secs(),
            })
        }
        Ok(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(EngineError::ToolMissing(YT_DLP))
        }
        Ok(Err(source)) => {
            return Err(EngineError::ToolStart {
                tool: YT_DLP,
                source,
            })
        }
        Ok(Ok(output)) => output,
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(cookie_error(&stderr, browser)
            .unwrap_or_else(|| EngineError::VideoInfo(error_line(&stderr))));
    }
    parse_info(&output.stdout)
}

/// Returns the error for a failed cookie read, when the output of yt-dlp says so.
/// It names the browser, so the user knows which setting to look at.
pub(super) fn cookie_error(stderr: &str, browser: Option<CookieBrowser>) -> Option<EngineError> {
    let browser = browser?;
    let is_cookie_failure = stderr.lines().any(|line| {
        let line = line.to_ascii_lowercase();
        // A hint such as "use --cookies-from-browser" is not a failure.
        let line = line.replace("--cookies-from-browser", "");
        line.contains("cookie") && COOKIE_FAILURES.iter().any(|word| line.contains(word))
    });
    is_cookie_failure.then(|| EngineError::BrowserCookies(browser.label()))
}

/// Returns the last `ERROR:` line of yt-dlp, or its last line, cut to `MAX_ERROR_CHARS`.
pub(super) fn error_line(stderr: &str) -> String {
    let lines = || {
        stderr
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
    };
    let line = lines()
        .rev()
        .find(|line| line.starts_with("ERROR:"))
        .map(|line| line.trim_start_matches("ERROR:").trim())
        .or_else(|| lines().next_back())
        .unwrap_or("no details were given");
    line.chars().take(MAX_ERROR_CHARS).collect()
}

/// Points a bare channel link on `youtube.com` at its Videos tab. The bare link lists
/// the tabs (Videos, Live, Shorts), not videos, and the Videos tab is what a user means.
pub(super) fn channel_videos_url(url: &str) -> String {
    let Ok(mut parsed) = reqwest::Url::parse(url) else {
        return url.to_owned();
    };
    let is_youtube = matches!(
        parsed.host_str(),
        Some("youtube.com" | "www.youtube.com" | "m.youtube.com")
    );
    let segments: Vec<String> = parsed.path_segments().map_or_else(Vec::new, |parts| {
        parts
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect()
    });
    let is_bare_channel = match segments.as_slice() {
        [handle] => handle.starts_with('@'),
        [kind, _] => matches!(kind.as_str(), "channel" | "c" | "user"),
        _ => false,
    };
    if !is_youtube || !is_bare_channel {
        return url.to_owned();
    }
    parsed.set_path(&format!("{}/videos", segments.join("/")));
    parsed.into()
}
