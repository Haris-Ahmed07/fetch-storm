//! Naming the audio tracks of a merged file.
//!
//! yt-dlp tags every merged audio stream with the language of the first one, so a player
//! shows "English" many times. After the download, a stream copy with ffmpeg sets the real
//! language and a readable title on each stream. The step is a courtesy: if anything fails,
//! the download stays as it is and nothing is reported.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use super::constants::{RETAG_MARK, RETAG_TIMEOUT};
use super::language::{iso639_2, language_name};
use super::process::tool_command;
use super::tracks::probe_streams;
use super::types::{StreamKind, VideoTools};
use crate::model::{AudioChoice, VideoOptions};

/// Returns the audio languages the selector asked for, in selector order, or an empty list
/// when the choice does not name languages.
fn expected_languages(options: &VideoOptions) -> Vec<&str> {
    match options {
        VideoOptions::Mp4 {
            audio: AudioChoice::AllTracks(langs),
            ..
        } if langs.len() >= 2 => langs.iter().map(String::as_str).collect(),
        VideoOptions::Mp4 {
            audio: AudioChoice::Language(code),
            ..
        } => vec![code.as_str()],
        _ => Vec::new(),
    }
}

/// Builds the ffmpeg arguments that copy `input` to `output` with a language tag and a title
/// on each audio stream. Returns `None` when the file has a different number of audio streams
/// than languages, which means the selector fell back and the order cannot be trusted.
/// A language that is not in the table gets a title but no language tag.
fn retag_args(
    expected: &[&str],
    audio_count: usize,
    input: &Path,
    output: &Path,
) -> Option<Vec<OsString>> {
    if expected.is_empty() || expected.len() != audio_count {
        return None;
    }
    let mut args: Vec<OsString> = ["-v", "error", "-y", "-i"].map(OsString::from).into();
    args.push(input.into());
    args.extend(["-map", "0", "-c", "copy"].map(OsString::from));
    for (index, code) in expected.iter().enumerate() {
        if let Some(tag) = iso639_2(code) {
            args.extend([
                format!("-metadata:s:a:{index}").into(),
                format!("language={tag}").into(),
            ]);
        }
        args.extend([
            format!("-metadata:s:a:{index}").into(),
            format!("title={}", language_name(code)).into(),
        ]);
    }
    args.push(output.into());
    Some(args)
}

/// Returns the temporary file next to the download, with the same extension so ffmpeg
/// picks the same container.
fn temp_path(file: &Path) -> PathBuf {
    let extension = file
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("mkv");
    file.with_extension(format!("{RETAG_MARK}.{extension}"))
}

/// Sets the language and title of each audio stream of the finished file. The new file
/// replaces the old one only on success. Any failure leaves the download untouched.
pub(super) async fn retag_audio(tools: &VideoTools, file: &Path, options: &VideoOptions) {
    let expected = expected_languages(options);
    if expected.is_empty() {
        return;
    }
    let Some(streams) = probe_streams(tools, file).await else {
        return;
    };
    let audio_count = streams
        .iter()
        .filter(|stream| stream.kind == StreamKind::Audio)
        .count();
    let temp = temp_path(file);
    let Some(args) = retag_args(&expected, audio_count, file, &temp) else {
        return;
    };
    let mut command = tool_command(&tools.ffmpeg);
    command
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // A timeout drops the future, which kills the child (`kill_on_drop`).
    let copied = matches!(
        tokio::time::timeout(RETAG_TIMEOUT, command.status()).await,
        Ok(Ok(status)) if status.success()
    );
    let replaced = copied && tokio::fs::rename(&temp, file).await.is_ok();
    if !replaced {
        // Best effort: a leftover temp file is harmless, and nothing else can be done.
        drop(tokio::fs::remove_file(&temp).await);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn as_text(args: Vec<OsString>) -> Vec<String> {
        args.into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    fn build(expected: &[&str], count: usize) -> Option<Vec<String>> {
        retag_args(
            expected,
            count,
            Path::new("/d/a.mkv"),
            Path::new("/d/a.retag.mkv"),
        )
        .map(as_text)
    }

    #[test]
    fn a_matching_count_tags_each_stream_in_selector_order() {
        let args = build(&["en-US", "es", "hi"], 3).expect("args");
        assert_eq!(
            args,
            [
                "-v",
                "error",
                "-y",
                "-i",
                "/d/a.mkv",
                "-map",
                "0",
                "-c",
                "copy",
                "-metadata:s:a:0",
                "language=eng",
                "-metadata:s:a:0",
                "title=English (en-US)",
                "-metadata:s:a:1",
                "language=spa",
                "-metadata:s:a:1",
                "title=Spanish",
                "-metadata:s:a:2",
                "language=hin",
                "-metadata:s:a:2",
                "title=Hindi",
                "/d/a.retag.mkv",
            ]
        );
    }

    #[test]
    fn a_different_count_means_the_fallback_ran_so_nothing_is_retagged() {
        assert_eq!(build(&["en", "hi"], 1), None);
        assert_eq!(build(&["en", "hi"], 3), None);
        assert_eq!(build(&[], 0), None);
    }

    #[test]
    fn an_unknown_code_gets_a_title_but_no_language_tag() {
        let args = build(&["xx"], 1).expect("args");
        assert!(args.contains(&"title=xx".to_owned()));
        assert!(!args.iter().any(|arg| arg.starts_with("language=")));
    }

    #[test]
    fn only_named_audio_languages_are_expected() {
        let mp4 = |audio| VideoOptions::Mp4 {
            max_height: None,
            subtitles: None,
            audio,
        };
        let langs = ["en".to_owned(), "hi".to_owned()];
        assert_eq!(
            expected_languages(&mp4(AudioChoice::all_tracks(&langs))),
            ["en", "hi"]
        );
        assert_eq!(
            expected_languages(&mp4(AudioChoice::language("hi").expect("hi"))),
            ["hi"]
        );
        assert!(expected_languages(&mp4(AudioChoice::Default)).is_empty());
        assert!(expected_languages(&mp4(AudioChoice::all_tracks(&langs[..1]))).is_empty());
        assert!(expected_languages(&VideoOptions::Mp3 { audio_kbps: 128 }).is_empty());
    }

    #[test]
    fn the_temp_file_sits_next_to_the_download_with_the_same_extension() {
        assert_eq!(
            temp_path(Path::new("/d/a b.mkv")),
            Path::new("/d/a b.retag.mkv")
        );
    }
}
