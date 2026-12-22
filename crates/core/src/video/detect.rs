//! Guessing the engine of a link from its text alone.

use reqwest::Url;

use super::constants::{MAGNET_SCHEME, TORRENT_SUFFIX, VIDEO_HOSTS};
use crate::model::Engine;

/// Guesses which engine fits a link, without any network request.
#[must_use]
pub fn detect_engine(link: &str) -> Engine {
    let link = link.trim();
    let Ok(url) = Url::parse(link) else {
        return Engine::Http;
    };
    if url.scheme() == MAGNET_SCHEME || url.path().to_ascii_lowercase().ends_with(TORRENT_SUFFIX) {
        return Engine::Torrent;
    }
    match url.host_str() {
        Some(host) if is_video_host(host) => Engine::Video,
        _ => Engine::Http,
    }
}

/// Returns `true` for a known video host or any of its subdomains.
fn is_video_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    VIDEO_HOSTS.iter().any(|known| {
        host == *known
            || host
                .strip_suffix(known)
                .is_some_and(|rest| rest.ends_with('.'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magnet_and_torrent_links_are_torrents() {
        assert_eq!(detect_engine("magnet:?xt=urn:btih:abc"), Engine::Torrent);
        assert_eq!(detect_engine("  MAGNET:?xt=urn:btih:abc "), Engine::Torrent);
        assert_eq!(
            detect_engine("https://example.com/files/a.TORRENT"),
            Engine::Torrent
        );
        assert_eq!(
            detect_engine("https://example.com/a.torrent?token=1"),
            Engine::Torrent
        );
    }

    #[test]
    fn known_video_sites_are_video() {
        for link in [
            "https://www.youtube.com/watch?v=abc",
            "https://youtu.be/abc",
            "https://m.youtube.com/watch?v=abc",
            "https://vimeo.com/123",
            "https://x.com/user/status/1",
            "https://www.tiktok.com/@a/video/1",
            "https://WWW.Facebook.com/watch/?v=1",
        ] {
            assert_eq!(detect_engine(link), Engine::Video, "{link}");
        }
    }

    #[test]
    fn other_links_are_http() {
        for link in [
            "https://example.com/file.zip",
            "http://127.0.0.1:8080/a",
            // Must not match on a host that only ends with the same letters.
            "https://notyoutube.com/a",
            "https://youtube.com.evil.example/a",
            "not a link",
        ] {
            assert_eq!(detect_engine(link), Engine::Http, "{link}");
        }
    }
}
