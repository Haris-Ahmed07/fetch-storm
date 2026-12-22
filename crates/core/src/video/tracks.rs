//! Checking a finished file for the audio and subtitle tracks the user picked.
//!
//! The check is a courtesy. If ffprobe is missing or fails, it says nothing, and a
//! finished download never fails because of it.

use std::path::Path;
use std::process::Stdio;

use super::constants::{
    LANGUAGE_ALIASES, MIN_MULTI_AUDIO, PROBE_ARGS, PROBE_AUDIO, PROBE_SUBTITLE, PROBE_TIMEOUT,
};
use super::language::language_name;
use super::process::tool_command;
use super::types::{ProbedStream, RawProbe, StreamKind, VideoTools};
use crate::model::{AudioChoice, VideoOptions};

/// Runs ffprobe on the finished file and returns a short notice when a picked track is
/// missing. Returns `None` when all tracks are there, or when the check cannot run.
pub(super) async fn check_tracks(
    tools: &VideoTools,
    file: &Path,
    options: &VideoOptions,
) -> Option<String> {
    // Audio-only jobs pick no tracks, so there is nothing to compare.
    let VideoOptions::Mp4 { .. } = options else {
        return None;
    };
    missing_tracks(options, &probe_streams(tools, file).await?)
}

/// Runs ffprobe on a file and returns its audio and subtitle streams. Returns `None` when
/// ffprobe is missing, fails, times out or prints something unreadable.
pub(super) async fn probe_streams(tools: &VideoTools, file: &Path) -> Option<Vec<ProbedStream>> {
    let mut command = tool_command(&tools.ffprobe());
    command
        .args(PROBE_ARGS)
        .arg("-i")
        .arg(file)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // A timeout drops the future, which kills the child (`kill_on_drop`).
    let output = tokio::time::timeout(PROBE_TIMEOUT, command.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_streams(&output.stdout)
}

/// Reads the audio and subtitle streams from the JSON of ffprobe. Returns `None` when the
/// JSON is invalid. Other stream kinds are dropped.
pub(super) fn parse_streams(json: &[u8]) -> Option<Vec<ProbedStream>> {
    let raw: RawProbe = serde_json::from_slice(json).ok()?;
    let streams = raw
        .streams?
        .into_iter()
        .filter_map(|stream| {
            let kind = match stream.codec_type.as_deref()? {
                PROBE_AUDIO => StreamKind::Audio,
                PROBE_SUBTITLE => StreamKind::Subtitle,
                _ => return None,
            };
            let language = stream
                .tags
                .and_then(|tags| tags.language)
                .map(|tag| tag.trim().to_ascii_lowercase())
                .filter(|tag| !tag.is_empty());
            Some(ProbedStream { kind, language })
        })
        .collect();
    Some(streams)
}

/// Returns `true` when two language codes name the same language, such as `fr` and `fre`.
fn same_language(wanted: &str, tag: &str) -> bool {
    let primary = |code: &str| {
        code.split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    let (wanted, tag) = (primary(wanted), primary(tag));
    wanted == tag
        || LANGUAGE_ALIASES
            .iter()
            .any(|group| group.contains(&wanted.as_str()) && group.contains(&tag.as_str()))
}

/// Joins the readable names of language codes.
fn names(codes: &[&str]) -> String {
    let names: Vec<String> = codes.iter().map(|code| language_name(code)).collect();
    names.join(", ")
}

/// Returns the wanted languages that the streams lack. Fewer streams than wanted languages
/// is what proves one is gone, so an unknown alias never raises a false notice.
fn missing_langs<'a>(wanted: &[&'a str], streams: &[&ProbedStream]) -> Vec<&'a str> {
    let shortfall = wanted.len().saturating_sub(streams.len());
    wanted
        .iter()
        .copied()
        .filter(|lang| {
            !streams
                .iter()
                .filter_map(|stream| stream.language.as_deref())
                .any(|tag| same_language(lang, tag))
        })
        .take(shortfall)
        .collect()
}

/// Compares the streams of the file with the picked options. Returns a notice such as
/// `Not on the site: Urdu subtitles, Hindi audio`, or `None` when nothing is missing.
///
/// A mismatch is only reported when the file gives enough proof, so a missing language
/// tag or an unknown alias never raises a false notice.
pub(super) fn missing_tracks(options: &VideoOptions, streams: &[ProbedStream]) -> Option<String> {
    let VideoOptions::Mp4 {
        subtitles, audio, ..
    } = options
    else {
        return None;
    };
    let of_kind = |kind| streams.iter().filter(move |stream| stream.kind == kind);
    let mut parts: Vec<String> = Vec::new();

    if let Some(choice) = subtitles {
        let wanted: Vec<&str> = choice.tracks().iter().map(|track| track.lang()).collect();
        let gone = missing_langs(&wanted, &of_kind(StreamKind::Subtitle).collect::<Vec<_>>());
        if !gone.is_empty() {
            parts.push(format!("{} subtitles", names(&gone)));
        }
    }

    match audio {
        AudioChoice::AllTracks(langs) if langs.len() >= MIN_MULTI_AUDIO => {
            let wanted: Vec<&str> = langs.iter().map(String::as_str).collect();
            let gone = missing_langs(&wanted, &of_kind(StreamKind::Audio).collect::<Vec<_>>());
            if !gone.is_empty() {
                parts.push(format!("{} audio", names(&gone)));
            }
        }
        AudioChoice::Language(code) => {
            let tags: Vec<&str> = of_kind(StreamKind::Audio)
                .filter_map(|stream| stream.language.as_deref())
                .collect();
            // With no tag at all the file cannot tell, so the check stays quiet.
            if !tags.is_empty() && !tags.iter().any(|tag| same_language(code, tag)) {
                parts.push(format!("{} audio", language_name(code)));
            }
        }
        AudioChoice::Default | AudioChoice::AllTracks(_) => {}
    }

    (!parts.is_empty()).then(|| format!("Not on the site: {}", parts.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{SubtitleChoice, SubtitleTrack};

    fn stream(kind: StreamKind, language: Option<&str>) -> ProbedStream {
        ProbedStream {
            kind,
            language: language.map(str::to_owned),
        }
    }

    fn options(langs: &[&str], audio: AudioChoice) -> VideoOptions {
        let tracks = langs
            .iter()
            .map(|lang| SubtitleTrack::new(lang, false).expect("lang"))
            .collect();
        VideoOptions::Mp4 {
            max_height: None,
            subtitles: SubtitleChoice::new(tracks, true),
            audio,
        }
    }

    #[test]
    fn streams_are_read_from_the_ffprobe_json() {
        let json = br#"{"streams":[
            {"codec_type":"video"},
            {"codec_type":"audio","tags":{"language":"ENG"}},
            {"codec_type":"audio"},
            {"codec_type":"subtitle","tags":{"language":"fra"}},
            {"codec_type":"attachment"}
        ]}"#;
        assert_eq!(
            parse_streams(json),
            Some(vec![
                stream(StreamKind::Audio, Some("eng")),
                stream(StreamKind::Audio, None),
                stream(StreamKind::Subtitle, Some("fra")),
            ])
        );
        assert_eq!(parse_streams(b"not json"), None);
        assert_eq!(parse_streams(b"{}"), None);
    }

    #[test]
    fn two_letter_and_three_letter_codes_match() {
        assert!(same_language("fr", "fre"));
        assert!(same_language("fr", "fra"));
        assert!(same_language("pt-BR", "por"));
        assert!(same_language("en", "en"));
        assert!(!same_language("en", "fra"));
    }

    #[test]
    fn nothing_is_reported_when_every_subtitle_is_there() {
        let streams = [
            stream(StreamKind::Subtitle, Some("eng")),
            stream(StreamKind::Subtitle, Some("fra")),
        ];
        assert_eq!(
            missing_tracks(&options(&["en", "fr"], AudioChoice::Default), &streams),
            None
        );
    }

    #[test]
    fn a_missing_subtitle_language_is_named() {
        let streams = [stream(StreamKind::Subtitle, Some("eng"))];
        assert_eq!(
            missing_tracks(&options(&["en", "ur"], AudioChoice::Default), &streams),
            Some("Not on the site: Urdu subtitles".to_owned())
        );
    }

    #[test]
    fn an_unknown_alias_does_not_raise_a_false_notice() {
        // Both streams are there, but the tag of one is not in the alias table.
        let streams = [
            stream(StreamKind::Subtitle, Some("eng")),
            stream(StreamKind::Subtitle, Some("zzz")),
        ];
        assert_eq!(
            missing_tracks(&options(&["en", "qq"], AudioChoice::Default), &streams),
            None
        );
    }

    #[test]
    fn a_missing_audio_language_is_named() {
        let hindi = AudioChoice::language("hi").expect("hi");
        let english_only = [stream(StreamKind::Audio, Some("eng"))];
        assert_eq!(
            missing_tracks(&options(&[], hindi.clone()), &english_only),
            Some("Not on the site: Hindi audio".to_owned())
        );
        let has_hindi = [stream(StreamKind::Audio, Some("hin"))];
        assert_eq!(
            missing_tracks(&options(&[], hindi.clone()), &has_hindi),
            None
        );
        // A file with no language tags cannot prove anything.
        let untagged = [stream(StreamKind::Audio, None)];
        assert_eq!(missing_tracks(&options(&[], hindi), &untagged), None);
    }

    #[test]
    fn subtitles_and_audio_are_reported_together() {
        let hindi = AudioChoice::language("hi").expect("hi");
        let streams = [stream(StreamKind::Audio, Some("eng"))];
        assert_eq!(
            missing_tracks(&options(&["ur"], hindi), &streams),
            Some("Not on the site: Urdu subtitles, Hindi audio".to_owned())
        );
    }

    #[test]
    fn audio_only_jobs_and_a_short_track_list_are_not_checked() {
        let streams = [stream(StreamKind::Audio, Some("eng"))];
        assert_eq!(
            missing_tracks(&VideoOptions::Mp3 { audio_kbps: 128 }, &streams),
            None
        );
        let one = AudioChoice::all_tracks(&["en".to_owned()]);
        assert_eq!(missing_tracks(&options(&[], one), &streams), None);
    }

    #[test]
    fn a_missing_language_of_all_tracks_is_named() {
        let all = AudioChoice::all_tracks(&["en".to_owned(), "hi".to_owned()]);
        let english_only = [stream(StreamKind::Audio, Some("eng"))];
        assert_eq!(
            missing_tracks(&options(&[], all.clone()), &english_only),
            Some("Not on the site: Hindi audio".to_owned())
        );
        let both = [
            stream(StreamKind::Audio, Some("eng")),
            stream(StreamKind::Audio, Some("hin")),
        ];
        assert_eq!(missing_tracks(&options(&[], all), &both), None);
    }
}
