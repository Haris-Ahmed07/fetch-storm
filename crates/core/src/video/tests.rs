//! Tests of reading video info: parsing, error texts and a fake yt-dlp.

#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::time::Duration;

use super::info::{channel_videos_url, cookie_error, error_line};
#[cfg(unix)]
use super::info::{fetch_info, fetch_info_within};
use super::parse::parse_info;
use super::quality::{default_height, playlist_qualities};
use super::types::{MediaInfo, Quality};
use crate::engine::EngineError;
use crate::model::CookieBrowser;

#[test]
fn a_bare_channel_link_points_at_its_videos_tab() {
    let cases = [
        (
            "https://www.youtube.com/@Studio",
            "https://www.youtube.com/@Studio/videos",
        ),
        (
            "https://youtube.com/@Studio/",
            "https://youtube.com/@Studio/videos",
        ),
        (
            "https://www.youtube.com/channel/UC123",
            "https://www.youtube.com/channel/UC123/videos",
        ),
        (
            "https://www.youtube.com/@Studio/shorts",
            "https://www.youtube.com/@Studio/shorts",
        ),
        (
            "https://www.youtube.com/watch?v=abc&list=RDabc",
            "https://www.youtube.com/watch?v=abc&list=RDabc",
        ),
        (
            "https://www.youtube.com/playlist?list=PL1",
            "https://www.youtube.com/playlist?list=PL1",
        ),
        ("https://vimeo.com/@someone", "https://vimeo.com/@someone"),
    ];
    for (input, expected) in cases {
        assert_eq!(channel_videos_url(input), expected, "{input}");
    }
}

const SINGLE: &str = include_str!("fixtures/single.json");
const PLAYLIST: &str = include_str!("fixtures/playlist.json");
const SUBTITLES: &str = include_str!("fixtures/subtitles.json");
const AUDIO: &str = include_str!("fixtures/audio.json");

#[test]
fn a_single_video_lists_heights_highest_first_with_sizes() {
    let MediaInfo::Video {
        title,
        qualities,
        subtitles,
        audio_langs,
    } = parse_info(SINGLE.as_bytes()).expect("parse")
    else {
        panic!("expected a video");
    };

    assert_eq!(title, "A Short Film");
    assert!(subtitles.is_empty());
    assert!(audio_langs.is_empty());
    let heights: Vec<u32> = qualities.iter().map(|q| q.height).collect();
    assert_eq!(heights, [2160, 1080, 720, 480, 360]);
    let sizes: Vec<Option<u64>> = qualities.iter().map(|q| q.size).collect();
    // Largest video-only stream plus the largest audio stream (1500).
    // 480p has no size. 360p already has sound, so nothing is added.
    assert_eq!(
        sizes,
        [Some(91_500), Some(21_500), Some(11_500), None, Some(5000)]
    );
}

#[test]
fn subtitle_languages_list_written_ones_first_then_auto_captions() {
    let MediaInfo::Video { subtitles, .. } = parse_info(SUBTITLES.as_bytes()).expect("parse")
    else {
        panic!("expected a video");
    };

    let found: Vec<(&str, &str, bool)> = subtitles
        .iter()
        .map(|lang| (lang.code.as_str(), lang.name.as_str(), lang.auto))
        .collect();
    // Live chat and the unsafe code are dropped. English is written, so its
    // automatic copy is dropped too. A language with no name shows its code.
    assert_eq!(
        found,
        [
            ("de", "de", false),
            ("en", "English", false),
            ("fr", "French", false),
            ("af", "Afrikaans", true),
            ("ja", "Japanese", true),
        ]
    );
    assert_eq!(subtitles[1].label(), "English [en]");
    assert_eq!(subtitles[0].label(), "de");
    assert_eq!(subtitles[4].label(), "Japanese [ja] (auto)");
    assert_eq!(subtitles[4].key(), "auto:ja");
    assert_eq!(subtitles[1].key(), "manual:en");
}

#[test]
fn audio_languages_come_from_formats_with_sound_only() {
    let MediaInfo::Video { audio_langs, .. } = parse_info(AUDIO.as_bytes()).expect("parse") else {
        panic!("expected a video");
    };
    // Video-only formats, formats with no language and unsafe codes are dropped.
    assert_eq!(audio_langs, ["en", "hi", "pt-BR"]);
}

#[test]
fn a_failed_cookie_read_names_the_browser() {
    let stderr = "WARNING: x\nERROR: could not find firefox cookies database in /home/u\n";
    let error = cookie_error(stderr, Some(CookieBrowser::Firefox)).expect("cookie error");
    assert!(error
        .to_string()
        .starts_with("Cannot read the Firefox login."));
    assert!(error.to_string().contains("Video login from browser"));
    // Without a chosen browser the cookies cannot be the cause.
    assert!(cookie_error(stderr, None).is_none());
    let hint = "ERROR: Sign in to confirm you are not a bot. Use --cookies-from-browser";
    assert!(cookie_error(hint, Some(CookieBrowser::Chrome)).is_none());
    assert!(cookie_error("ERROR: Video unavailable", Some(CookieBrowser::Chrome)).is_none());
    let locked = "ERROR: Failed to decrypt cookies: keyring locked";
    assert!(cookie_error(locked, Some(CookieBrowser::Brave)).is_some());
}

#[test]
fn a_playlist_lists_entries_and_skips_unusable_ones() {
    let MediaInfo::Playlist { title, entries } = parse_info(PLAYLIST.as_bytes()).expect("parse")
    else {
        panic!("expected a playlist");
    };

    assert_eq!(title, "My Playlist");
    let found: Vec<(&str, &str)> = entries
        .iter()
        .map(|e| (e.title.as_str(), e.url.as_str()))
        .collect();
    // The null entry and the ftp link are dropped.
    assert_eq!(
        found,
        [
            ("First", "https://www.youtube.com/watch?v=one"),
            ("Second", "https://www.youtube.com/watch?v=two"),
            ("four", "https://vimeo.com/4"),
        ]
    );
}

#[test]
fn bad_json_is_an_error() {
    assert!(matches!(
        parse_info(b"not json"),
        Err(EngineError::VideoInfo(_))
    ));
}

#[test]
fn the_default_height_is_the_best_up_to_1080() {
    let at = |heights: &[u32]| -> Vec<Quality> {
        heights
            .iter()
            .map(|&height| Quality { height, size: None })
            .collect()
    };
    assert_eq!(default_height(&at(&[2160, 1080, 720])), Some(1080));
    assert_eq!(default_height(&at(&[2160, 1440, 720])), Some(720));
    assert_eq!(default_height(&at(&[2160, 1440])), Some(1440));
    assert_eq!(default_height(&[]), None);
    assert_eq!(default_height(&playlist_qualities()), Some(1080));
}

#[test]
fn error_text_prefers_the_error_line() {
    let stderr = "WARNING: x\nERROR: [youtube] abc: Video unavailable\n";
    assert_eq!(error_line(stderr), "[youtube] abc: Video unavailable");
    assert_eq!(error_line("only a note"), "only a note");
    assert_eq!(error_line(""), "no details were given");
}

#[cfg(unix)]
mod with_fake_tool {
    use super::*;
    use crate::video::test_support::write_script;

    #[tokio::test]
    async fn fetch_info_reads_the_tool_output() {
        let dir = tempfile::tempdir().expect("temp dir");
        let json = dir.path().join("single.json");
        std::fs::write(&json, SINGLE).expect("write json");
        // The script also checks that the link comes after `--`.
        let tool = write_script(
            dir.path(),
            "yt-dlp",
            &format!("[ \"$5\" = \"--\" ] || exit 3\ncat '{}'", json.display()),
        );

        let info = fetch_info(&tool, "https://youtu.be/abc", None)
            .await
            .expect("info");

        assert!(matches!(info, MediaInfo::Video { .. }));
    }

    #[tokio::test]
    async fn the_chosen_browser_is_passed_before_the_separator() {
        let dir = tempfile::tempdir().expect("temp dir");
        let json = dir.path().join("single.json");
        std::fs::write(&json, SINGLE).expect("write json");
        let tool = write_script(
            dir.path(),
            "yt-dlp",
            &format!(
                "[ \"$5\" = \"--cookies-from-browser\" ] && [ \"$6\" = \"brave\" ] \
                 && [ \"$7\" = \"--\" ] || exit 3\ncat '{}'",
                json.display()
            ),
        );

        let info = fetch_info(&tool, "https://youtu.be/abc", Some(CookieBrowser::Brave)).await;

        assert!(matches!(info, Ok(MediaInfo::Video { .. })), "{info:?}");
    }

    #[tokio::test]
    async fn an_unreadable_login_gives_the_browser_error() {
        let dir = tempfile::tempdir().expect("temp dir");
        let tool = write_script(
            dir.path(),
            "yt-dlp",
            "echo 'ERROR: could not find chrome cookies database' >&2\nexit 1",
        );

        let error = fetch_info(&tool, "https://youtu.be/abc", Some(CookieBrowser::Chrome))
            .await
            .expect_err("fails");

        assert!(matches!(error, EngineError::BrowserCookies("Chrome")));
    }

    #[tokio::test]
    async fn a_failing_tool_gives_its_error_line() {
        let dir = tempfile::tempdir().expect("temp dir");
        let tool = write_script(
            dir.path(),
            "yt-dlp",
            "echo 'ERROR: Private video' >&2\nexit 1",
        );

        let error = fetch_info(&tool, "https://youtu.be/abc", None)
            .await
            .expect_err("fails");

        assert_eq!(
            error.to_string(),
            "cannot read the video details: Private video"
        );
    }

    #[tokio::test]
    async fn a_slow_tool_times_out() {
        let dir = tempfile::tempdir().expect("temp dir");
        let tool = write_script(dir.path(), "yt-dlp", "exec sleep 5");

        let error = fetch_info_within(
            &tool,
            "https://youtu.be/abc",
            None,
            Duration::from_millis(100),
        )
        .await
        .expect_err("times out");

        assert!(matches!(error, EngineError::ToolTimeout { .. }));
    }

    #[tokio::test]
    async fn a_missing_tool_is_reported() {
        let error = fetch_info(Path::new("/no/such/yt-dlp"), "https://youtu.be/abc", None)
            .await
            .expect_err("missing");
        assert!(matches!(error, EngineError::ToolMissing("yt-dlp")));
    }
}
