//! Building the yt-dlp command line for one download.

use std::ffi::OsString;

use super::constants::{
    BEST_AUDIO_FORMAT, MIN_MULTI_AUDIO, NO_DRC_FILTER, OUTPUT_TEMPLATE, PROGRESS_FIELDS,
    PROGRESS_PREFIX,
};
use super::types::VideoArgs;
use crate::model::{output_container, AudioChoice, SubtitleChoice, VideoOptions};

/// Builds the argument list for one download. Each item is its own argument, so no shell
/// is involved and the link cannot be read as an option: it comes after `--`.
#[must_use]
pub fn build_args(args: &VideoArgs<'_>) -> Vec<OsString> {
    let fields: Vec<String> = PROGRESS_FIELDS
        .iter()
        .map(|field| format!("%(progress.{field})s"))
        .collect();
    let mut list: Vec<OsString> = vec![
        "--newline".into(),
        "--no-colors".into(),
        // A link with a playlist id would otherwise download the whole playlist.
        "--no-playlist".into(),
        // `--print` makes yt-dlp quiet, so `--progress` is needed to get the progress lines back.
        "--progress".into(),
        "--ffmpeg-location".into(),
        args.ffmpeg_dir.into(),
        "-o".into(),
        args.save_dir.join(OUTPUT_TEMPLATE).into(),
        "--continue".into(),
        "--progress-template".into(),
        format!("download:{PROGRESS_PREFIX} {}", fields.join(" ")).into(),
        "--print".into(),
        "after_move:filepath".into(),
    ];
    if let Some(rate) = args.limit_rate {
        list.extend(["--limit-rate".into(), rate.to_string().into()]);
    }
    if let Some(browser) = args.browser {
        list.extend(["--cookies-from-browser".into(), browser.as_str().into()]);
    }
    // Both formats carry the title and uploader in the file tags.
    list.push("--embed-metadata".into());
    match args.options {
        VideoOptions::Mp4 {
            max_height,
            subtitles,
            audio,
        } => {
            list.extend(["-f".into(), format_selector(*max_height, audio).into()]);
            if joins_audio(audio) {
                list.push("--audio-multistreams".into());
            }
            // The container follows the tracks: MKV holds many of them, MP4 does not.
            let container = output_container(args.options).extension();
            list.extend(["--merge-output-format".into(), container.into()]);
            if let Some(subtitles) = subtitles {
                list.extend(subtitle_args(subtitles));
            }
        }
        VideoOptions::Mp3 { audio_kbps } => {
            list.extend(["-x".into(), "--audio-format".into(), "mp3".into()]);
            list.extend(["--audio-quality".into(), format!("{audio_kbps}K").into()]);
            // Sites often serve WebP covers, which MP3 cannot hold. ffmpeg turns them into JPEG.
            list.extend(["--convert-thumbnails".into(), "jpg".into()]);
            list.push("--embed-thumbnail".into());
        }
    }
    list.extend(["--".into(), args.url.into()]);
    list
}

/// Returns `true` when the choice joins several audio streams, which needs `--audio-multistreams`.
fn joins_audio(audio: &AudioChoice) -> bool {
    matches!(audio, AudioChoice::AllTracks(langs) if langs.len() >= MIN_MULTI_AUDIO)
}

/// Builds the `-f` selector: the wanted audio first, then the best audio, then a single
/// file. The last choices cover direct media links that report no height.
fn format_selector(max_height: Option<u32>, audio: &AudioChoice) -> String {
    let wanted: Vec<String> = match audio {
        AudioChoice::Default => vec![BEST_AUDIO_FORMAT.to_owned()],
        AudioChoice::Language(code) => {
            vec![
                format!("{BEST_AUDIO_FORMAT}[language={code}]"),
                BEST_AUDIO_FORMAT.to_owned(),
            ]
        }
        // One best stream per language, joined with `+`. The plain `ba` is the fallback.
        AudioChoice::AllTracks(langs) if joins_audio(audio) => {
            let streams: Vec<String> = langs
                .iter()
                .map(|code| format!("{BEST_AUDIO_FORMAT}[language={code}]{NO_DRC_FILTER}"))
                .collect();
            vec![streams.join("+"), BEST_AUDIO_FORMAT.to_owned()]
        }
        AudioChoice::AllTracks(_) => vec![BEST_AUDIO_FORMAT.to_owned()],
    };
    let with_video = |video: &str| -> Vec<String> {
        wanted
            .iter()
            .map(|audio| format!("{video}+{audio}"))
            .collect()
    };
    let mut choices: Vec<String> = Vec::new();
    if let Some(h) = max_height {
        choices.extend(with_video(&format!("bv*[height<={h}]")));
        choices.push(format!("b[height<={h}]"));
    }
    choices.extend(with_video("bv*"));
    choices.push("b".to_owned());
    choices.join("/")
}

/// Builds the flags for the picked subtitle languages. Every code was checked when the
/// choice was made, and it follows its flag, so it cannot be read as a flag.
fn subtitle_args(subtitles: &SubtitleChoice) -> Vec<OsString> {
    let langs: Vec<&str> = subtitles
        .tracks()
        .iter()
        .map(|track| track.lang())
        .collect();
    let mut list: Vec<OsString> = vec!["--sub-langs".into(), langs.join(",").into()];
    if subtitles.any_auto() {
        list.push("--write-auto-subs".into());
    }
    if subtitles.embed() {
        // Embedding also writes the subtitles, and yt-dlp deletes the files afterwards.
        list.push("--embed-subs".into());
    } else {
        list.extend(["--write-subs".into(), "--convert-subs".into(), "srt".into()]);
    }
    list
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::model::{CookieBrowser, SubtitleTrack};

    fn build(options: VideoOptions) -> Vec<String> {
        build_with_limit(options, None)
    }

    fn build_with_limit(options: VideoOptions, limit_rate: Option<u64>) -> Vec<String> {
        build_full(options, None, limit_rate)
    }

    fn build_full(
        options: VideoOptions,
        browser: Option<CookieBrowser>,
        limit_rate: Option<u64>,
    ) -> Vec<String> {
        build_args(&VideoArgs {
            url: "https://youtu.be/abc",
            save_dir: Path::new("/save"),
            ffmpeg_dir: Path::new("/tools"),
            options: &options,
            browser,
            limit_rate,
        })
        .into_iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
    }

    fn mp4(max_height: Option<u32>) -> VideoOptions {
        VideoOptions::Mp4 {
            max_height,
            subtitles: None,
            audio: AudioChoice::Default,
        }
    }

    fn mp4_audio(max_height: Option<u32>, audio: AudioChoice) -> VideoOptions {
        VideoOptions::Mp4 {
            max_height,
            subtitles: None,
            audio,
        }
    }

    /// Builds a subtitle choice from `(code, auto)` pairs.
    fn picks(tracks: &[(&str, bool)], embed: bool) -> SubtitleChoice {
        let tracks = tracks
            .iter()
            .map(|&(lang, auto)| SubtitleTrack::new(lang, auto).expect("lang"))
            .collect();
        SubtitleChoice::new(tracks, embed).expect("choice")
    }

    fn mp4_with(subtitles: SubtitleChoice) -> VideoOptions {
        VideoOptions::Mp4 {
            max_height: None,
            subtitles: Some(subtitles),
            audio: AudioChoice::Default,
        }
    }

    fn value_after<'a>(list: &'a [String], flag: &str) -> &'a str {
        let index = list.iter().position(|arg| arg == flag).expect("flag");
        &list[index + 1]
    }

    #[test]
    fn mp4_arguments_pick_the_height_and_merge_to_mp4() {
        let list = build(mp4(Some(720)));

        assert_eq!(
            value_after(&list, "-f"),
            "bv*[height<=720]+ba/b[height<=720]/bv*+ba/b"
        );
        assert_eq!(value_after(&list, "--merge-output-format"), "mp4");
        assert!(!has(&list, "--audio-multistreams"));
        assert!(!list.contains(&"-x".to_owned()));
        assert_eq!(value_after(&list, "--ffmpeg-location"), "/tools");
        // Built with join so the expected separator matches the platform.
        let output = Path::new("/save").join("%(title).100B [%(id)s].%(ext)s");
        assert_eq!(value_after(&list, "-o"), output.to_string_lossy());
        for flag in ["--newline", "--no-colors", "--continue"] {
            assert!(list.contains(&flag.to_owned()), "{flag}");
        }
        assert_eq!(value_after(&list, "--print"), "after_move:filepath");
        assert_eq!(
            value_after(&list, "--progress-template"),
            "download:SGPROG %(progress.downloaded_bytes)s %(progress.total_bytes)s \
             %(progress.total_bytes_estimate)s %(progress.speed)s %(progress.eta)s"
        );
    }

    #[test]
    fn mp4_without_a_height_takes_the_best() {
        let list = build(mp4(None));
        assert_eq!(value_after(&list, "-f"), "bv*+ba/b");
    }

    #[test]
    fn mp3_arguments_extract_audio_at_the_bitrate() {
        let list = build(VideoOptions::Mp3 { audio_kbps: 192 });

        assert!(list.contains(&"-x".to_owned()));
        assert_eq!(value_after(&list, "--audio-format"), "mp3");
        assert_eq!(value_after(&list, "--audio-quality"), "192K");
        assert!(!list.contains(&"-f".to_owned()));
        assert!(!list.contains(&"--merge-output-format".to_owned()));
    }

    #[test]
    fn a_rate_limit_is_passed_only_when_there_is_one() {
        let mp3 = VideoOptions::Mp3 { audio_kbps: 128 };
        let limited = build_with_limit(mp3.clone(), Some(65_536));
        assert_eq!(value_after(&limited, "--limit-rate"), "65536");
        assert!(!build(mp3).contains(&"--limit-rate".to_owned()));
        assert_eq!(limited[limited.len() - 2], "--");
    }

    #[test]
    fn the_link_is_the_last_argument_after_a_separator() {
        let list = build(VideoOptions::Mp3 { audio_kbps: 128 });
        assert_eq!(list[list.len() - 2], "--");
        assert_eq!(list[list.len() - 1], "https://youtu.be/abc");
    }

    fn has(list: &[String], flag: &str) -> bool {
        list.contains(&flag.to_owned())
    }

    #[test]
    fn mp3_embeds_the_cover_and_the_tags() {
        let list = build(VideoOptions::Mp3 { audio_kbps: 192 });
        assert!(has(&list, "--embed-thumbnail"));
        assert!(has(&list, "--embed-metadata"));
        assert_eq!(value_after(&list, "--convert-thumbnails"), "jpg");
        // ffmpeg does the conversion, so it must be found where the app keeps it.
        assert_eq!(value_after(&list, "--ffmpeg-location"), "/tools");
    }

    #[test]
    fn mp4_embeds_the_tags_but_no_cover() {
        let list = build(mp4(None));
        assert!(has(&list, "--embed-metadata"));
        assert!(!has(&list, "--embed-thumbnail"));
        assert!(!has(&list, "--convert-thumbnails"));
    }

    #[test]
    fn a_written_subtitle_is_saved_as_srt_next_to_the_file() {
        let list = build(mp4_with(picks(&[("en", false)], false)));
        assert_eq!(value_after(&list, "--sub-langs"), "en");
        assert!(has(&list, "--write-subs"));
        assert_eq!(value_after(&list, "--convert-subs"), "srt");
        assert!(!has(&list, "--write-auto-subs"));
        assert!(!has(&list, "--embed-subs"));
        assert_eq!(value_after(&list, "--merge-output-format"), "mp4");
    }

    #[test]
    fn auto_captions_also_ask_for_auto_subs() {
        let list = build(mp4_with(picks(&[("de", true)], false)));
        assert!(has(&list, "--write-auto-subs"));
        assert!(has(&list, "--write-subs"));
        assert_eq!(value_after(&list, "--sub-langs"), "de");
    }

    #[test]
    fn embedded_subtitles_use_embed_subs_and_no_srt() {
        let list = build(mp4_with(picks(&[("fr", true)], true)));
        assert!(has(&list, "--embed-subs"));
        assert!(has(&list, "--write-auto-subs"));
        // Embedded subtitles pick MKV by themselves.
        assert_eq!(value_after(&list, "--merge-output-format"), "mkv");
        assert_eq!(value_after(&list, "--sub-langs"), "fr");
        assert!(!has(&list, "--write-subs"));
        assert!(!has(&list, "--convert-subs"));
    }

    #[test]
    fn several_subtitles_share_one_sub_langs_list() {
        let list = build(mp4_with(picks(&[("en", false), ("fr", false)], true)));
        assert_eq!(value_after(&list, "--sub-langs"), "en,fr");
        assert!(has(&list, "--embed-subs"));
        assert!(!has(&list, "--write-auto-subs"));
    }

    #[test]
    fn one_auto_language_among_manual_ones_asks_for_auto_subs() {
        let list = build(mp4_with(picks(&[("en", false), ("de", true)], false)));
        assert_eq!(value_after(&list, "--sub-langs"), "en,de");
        assert!(has(&list, "--write-auto-subs"));
        assert!(has(&list, "--write-subs"));
    }

    #[test]
    fn a_bad_language_code_never_reaches_the_command_line() {
        assert_eq!(SubtitleTrack::new("en,--exec", false), None);
        assert_eq!(AudioChoice::language("hi]/b"), None);
    }

    #[test]
    fn an_audio_language_is_preferred_with_a_fallback() {
        let hindi = AudioChoice::language("hi").expect("hi");
        let list = build(mp4_audio(Some(1080), hindi.clone()));
        assert_eq!(
            value_after(&list, "-f"),
            "bv*[height<=1080]+ba[language=hi]/bv*[height<=1080]+ba/b[height<=1080]\
             /bv*+ba[language=hi]/bv*+ba/b"
        );
        assert_eq!(value_after(&list, "--merge-output-format"), "mp4");
        assert!(!has(&list, "--audio-multistreams"));
        let list = build(mp4_audio(None, hindi));
        assert_eq!(value_after(&list, "-f"), "bv*+ba[language=hi]/bv*+ba/b");
    }

    fn all_tracks(langs: &[&str]) -> AudioChoice {
        let langs: Vec<String> = langs.iter().map(|&code| code.to_owned()).collect();
        AudioChoice::all_tracks(&langs)
    }

    #[test]
    fn all_audio_with_several_languages_joins_one_stream_per_language_into_mkv() {
        let list = build(mp4_audio(Some(720), all_tracks(&["en", "hi"])));
        let pair = "ba[language=en][format_id!*=drc]+ba[language=hi][format_id!*=drc]";
        assert_eq!(
            value_after(&list, "-f"),
            format!(
                "bv*[height<=720]+{pair}/bv*[height<=720]+ba/b[height<=720]\
                 /bv*+{pair}/bv*+ba/b"
            )
        );
        assert!(has(&list, "--audio-multistreams"));
        assert_eq!(value_after(&list, "--merge-output-format"), "mkv");
        // The compressed copies are left out, and mergeall is never used.
        assert!(value_after(&list, "-f").contains("[format_id!*=drc]"));
        assert!(!value_after(&list, "-f").contains("mergeall"));
    }

    #[test]
    fn all_audio_with_one_or_no_language_takes_the_single_best_audio() {
        for choice in [all_tracks(&["en"]), all_tracks(&[])] {
            let list = build(mp4_audio(Some(720), choice));
            assert_eq!(
                value_after(&list, "-f"),
                "bv*[height<=720]+ba/b[height<=720]/bv*+ba/b"
            );
            assert!(!has(&list, "--audio-multistreams"));
            // The file is still MKV, since the owner asked to keep every track.
            assert_eq!(value_after(&list, "--merge-output-format"), "mkv");
        }
    }

    #[test]
    fn subtitles_can_be_embedded_in_an_mkv() {
        let options = VideoOptions::Mp4 {
            max_height: None,
            subtitles: Some(picks(&[("en", false), ("es", false)], true)),
            audio: all_tracks(&["en", "hi"]),
        };
        let list = build(options);
        assert_eq!(value_after(&list, "--merge-output-format"), "mkv");
        assert_eq!(value_after(&list, "--sub-langs"), "en,es");
        assert!(has(&list, "--embed-subs"));
    }

    #[test]
    fn all_audio_with_embedded_subtitles_makes_one_mkv_file() {
        let options = VideoOptions::Mp4 {
            max_height: Some(1080),
            subtitles: Some(picks(&[("en", false), ("fr", true), ("de", false)], true)),
            audio: all_tracks(&["en", "hi"]),
        };
        let list = build(options);
        assert_eq!(value_after(&list, "--merge-output-format"), "mkv");
        assert!(has(&list, "--audio-multistreams"));
        assert_eq!(value_after(&list, "--sub-langs"), "en,fr,de");
        assert!(has(&list, "--embed-subs"));
        assert!(has(&list, "--write-auto-subs"));
        // No separate subtitle files are kept next to the video.
        assert!(!has(&list, "--write-subs"));
        assert!(!has(&list, "--convert-subs"));
    }

    #[test]
    fn no_subtitle_flags_without_a_choice_or_for_mp3() {
        for list in [
            build(mp4(None)),
            build(VideoOptions::Mp3 { audio_kbps: 128 }),
        ] {
            for flag in [
                "--sub-langs",
                "--write-subs",
                "--embed-subs",
                "--write-auto-subs",
            ] {
                assert!(!has(&list, flag), "{flag}");
            }
        }
    }

    #[test]
    fn the_browser_login_is_passed_only_when_one_is_chosen() {
        let mp3 = VideoOptions::Mp3 { audio_kbps: 128 };
        let list = build_full(mp3.clone(), Some(CookieBrowser::Firefox), None);
        assert_eq!(value_after(&list, "--cookies-from-browser"), "firefox");
        assert_eq!(list[list.len() - 2], "--");
        assert!(!has(&build(mp3), "--cookies-from-browser"));
    }
}
