//! One row of the add dialog review list, with its format, quality and checksum controls.

use dioxus::prelude::*;
use fetchstorm_core::check::LinkCheck;
use fetchstorm_core::model::Engine;
use fetchstorm_core::video::{language_name, MediaInfo, Quality, AUDIO_BITRATES};

use super::add_plan::CheckRow;
use super::download_list::engine_label;
use crate::format::{format_bytes, format_eta, format_speed};

const FORMAT_MP4: &str = "mp4";
const FORMAT_MP3: &str = "mp3";
const UNKNOWN: &str = "unknown";
const AUDIO_DEFAULT: &str = "";
const AUDIO_DEFAULT_LABEL: &str = "Default";
const LOADING_TORRENT: &str = "Loading torrent info";
const CHECKSUM_PLACEHOLDER: &str = "sha256:<hex>, md5:<hex>, sha1:<hex> or bare hex";

pub type Rows = Signal<Option<Vec<CheckRow>>>;

/// Applies a change to one row of the review list.
fn update_row(mut rows: Rows, index: usize, change: impl FnOnce(&mut CheckRow)) {
    if let Some(row) = rows.write().as_mut().and_then(|list| list.get_mut(index)) {
        change(row);
    }
}

/// Text for a three-state flag. An unknown value shows a dash.
fn yes_no(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "yes",
        Some(false) => "no",
        None => "-",
    }
}

/// The label of a video quality with its estimated size.
fn quality_label(quality: &Quality) -> String {
    match quality.size {
        Some(size) => format!("{}p (about {})", quality.height, format_bytes(size)),
        None => format!("{}p", quality.height),
    }
}

/// The measured speed of a link with the time the whole file would take.
fn speed_text(check: &LinkCheck) -> String {
    let Some(speed) = check.speed else {
        return UNKNOWN.to_owned();
    };
    match (speed.bytes_per_sec(), speed.eta_for(check.size)) {
        (Some(rate), Some(eta)) => format!("{}, about {}", format_speed(rate), format_eta(eta)),
        (Some(rate), None) => format_speed(rate),
        (None, _) => UNKNOWN.to_owned(),
    }
}

/// One checked link: badge, name, size, resume support, speed or error, and for a
/// video the format, quality and playlist choices.
#[component]
pub fn CheckRowView(index: usize, row: CheckRow, rows: Rows, disabled: bool) -> Element {
    let title = row
        .check
        .as_ref()
        .and_then(|check| check.title.clone())
        .unwrap_or_else(|| row.url.clone());
    let details = row.check.as_ref().filter(|check| check.error.is_none());
    let has_options = details.is_some_and(|check| check.media.is_some());

    rsx! {
        div { class: "check-row",
            div { class: "check-main",
                span { class: "badge", "{engine_label(row.engine)}" }
                span { class: "check-title", title: "{row.url}", "{title}" }
                if row.is_pending() && row.engine == Engine::Torrent {
                    span { class: "check-meta", "{LOADING_TORRENT}..." }
                } else if row.is_pending() {
                    span { class: "check-meta", "Checking..." }
                }
            }
            if let Some(check) = details {
                div { class: "check-meta",
                    span { "Size: {row.size().map_or_else(|| UNKNOWN.to_owned(), format_bytes)}" }
                    if row.engine == Engine::Http {
                        span { "Resume: {yes_no(check.resumable)}" }
                        span { "Speed: {speed_text(check)}" }
                    }
                }
            }
            if let Some(message) = row.error() {
                p { class: "check-error", role: "alert", "{message}" }
            }
            if row.takes_checksum() {
                ChecksumField { index, row: row.clone(), rows, disabled }
            }
            if has_options {
                VideoChoices { index, row: row.clone(), rows, disabled }
            }
            if row.torrent().is_some() && row.error().is_none() {
                TorrentFiles { index, row: row.clone(), rows, disabled }
            }
        }
    }
}

/// The optional checksum of an HTTP link. A bad value shows its reason under the field.
#[component]
fn ChecksumField(index: usize, row: CheckRow, rows: Rows, disabled: bool) -> Element {
    let error = row.checksum_error();
    let field_id = format!("checksum-{index}");

    rsx! {
        div { class: "check-checksum",
            label { class: "check-checksum-label", r#for: "{field_id}", "Checksum (optional)" }
            input {
                id: "{field_id}",
                class: "input input-sm",
                r#type: "text",
                placeholder: CHECKSUM_PLACEHOLDER,
                spellcheck: "false",
                autocomplete: "off",
                disabled,
                aria_invalid: "{error.is_some()}",
                value: "{row.checksum}",
                oninput: move |event| {
                    let text = event.value();
                    update_row(rows, index, |row| row.checksum = text);
                },
            }
        }
        if let Some(message) = &error {
            p { class: "check-error", role: "alert", "{message}" }
        }
    }
}

/// The files of a torrent, each with a check box. The unchecked ones are not downloaded.
#[component]
fn TorrentFiles(index: usize, row: CheckRow, rows: Rows, disabled: bool) -> Element {
    let files = row
        .torrent()
        .map_or_else(Vec::new, |meta| meta.files.clone());
    let all_checked = row.files.iter().all(|&on| on);

    rsx! {
        div { class: "playlist",
            label { class: "playlist-all",
                input {
                    r#type: "checkbox",
                    disabled,
                    checked: all_checked,
                    onchange: move |event| {
                        let on = event.checked();
                        update_row(
                            rows,
                            index,
                            |row| row.files.iter_mut().for_each(|flag| *flag = on),
                        );
                    },
                }
                "Select all"
            }
            // The position in the list is the file index, because the files are in torrent order.
            for (position , file) in files.into_iter().enumerate() {
                label { class: "playlist-entry", key: "{position}",
                    input {
                        r#type: "checkbox",
                        disabled,
                        checked: row.files.get(position).copied().unwrap_or(false),
                        onchange: move |event| {
                            let on = event.checked();
                            update_row(
                                rows,
                                index,
                                |row| {
                                    if let Some(flag) = row.files.get_mut(position) {
                                        *flag = on;
                                    }
                                },
                            );
                        },
                    }
                    span { class: "check-title", title: "{file.path}", "{file.path}" }
                    span { class: "check-meta", "{format_bytes(file.size)}" }
                }
            }
        }
    }
}

/// Renders the format, quality and subtitle controls of a video row.
#[component]
fn VideoChoices(index: usize, row: CheckRow, rows: Rows, disabled: bool) -> Element {
    let choice = &row.choice;
    let qualities = row.qualities();
    let subtitle_langs = row.subtitle_langs().to_vec();
    let audio_langs = row.audio_langs().to_vec();
    // One language is no choice, so the dropdown shows only when there are several.
    let shows_audio = !choice.audio_only && audio_langs.len() > 1;
    let audio_value = choice
        .audio_lang
        .clone()
        .unwrap_or_else(|| AUDIO_DEFAULT.to_owned());
    let subtitle_summary = choice.subtitle_summary();
    let format_value = if choice.audio_only {
        FORMAT_MP3
    } else {
        FORMAT_MP4
    };
    let hint = choice.container_hint();
    let playlist = match row.media() {
        Some(MediaInfo::Playlist { entries, .. }) => Some(entries.clone()),
        _ => None,
    };

    rsx! {
        div { class: "check-options",
            label { class: "option",
                "Format"
                select {
                    class: "select",
                    disabled,
                    value: "{format_value}",
                    onchange: move |event| {
                        let audio_only = event.value() == FORMAT_MP3;
                        update_row(rows, index, |row| row.choice.audio_only = audio_only);
                    },
                    option { value: FORMAT_MP4, selected: !choice.audio_only, "MP4 (video)" }
                    option { value: FORMAT_MP3, selected: choice.audio_only, "MP3 (audio only)" }
                }
            }
            if choice.audio_only {
                label { class: "option",
                    "Bitrate"
                    select {
                        class: "select",
                        disabled,
                        onchange: move |event| {
                            if let Ok(kbps) = event.value().parse::<u32>() {
                                update_row(rows, index, |row| row.choice.audio_kbps = kbps);
                            }
                        },
                        for kbps in AUDIO_BITRATES {
                            option {
                                value: "{kbps}",
                                selected: choice.audio_kbps == kbps,
                                "{kbps} kbps"
                            }
                        }
                    }
                }
            } else if !qualities.is_empty() {
                label { class: "option",
                    "Quality"
                    select {
                        class: "select",
                        disabled,
                        onchange: move |event| {
                            if let Ok(height) = event.value().parse::<u32>() {
                                update_row(rows, index, |row| row.choice.height = Some(height));
                            }
                        },
                        for quality in qualities {
                            option {
                                value: "{quality.height}",
                                selected: choice.height == Some(quality.height),
                                "{quality_label(&quality)}"
                            }
                        }
                    }
                }
            }
            if shows_audio {
                label { class: "option",
                    "Audio"
                    select {
                        class: "select",
                        disabled: disabled || choice.all_audio,
                        value: "{audio_value}",
                        onchange: move |event| {
                            let code = Some(event.value()).filter(|code| code != AUDIO_DEFAULT);
                            update_row(rows, index, |row| row.choice.audio_lang = code);
                        },
                        option {
                            value: AUDIO_DEFAULT,
                            selected: choice.audio_lang.is_none(),
                            "{AUDIO_DEFAULT_LABEL}"
                        }
                        for code in audio_langs.iter() {
                            option {
                                value: "{code}",
                                selected: audio_value == *code,
                                "{language_name(code)}"
                            }
                        }
                    }
                }
            }
            if shows_audio {
                label { class: "option",
                    input {
                        r#type: "checkbox",
                        disabled,
                        checked: choice.all_audio,
                        onchange: move |event| {
                            let on = event.checked();
                            update_row(rows, index, |row| row.choice.all_audio = on);
                        },
                    }
                    "Keep all audio tracks"
                }
            }
            if !choice.audio_only && !subtitle_langs.is_empty() {
                div { class: "option option-wide",
                    "Subtitles"
                    details { class: "multi-pick",
                        summary { class: "select subtitle-select", "{subtitle_summary}" }
                        div { class: "playlist multi-list",
                            for lang in subtitle_langs.iter() {
                                label { class: "playlist-entry", key: "{lang.key()}",
                                    input {
                                        r#type: "checkbox",
                                        disabled,
                                        checked: choice.has_subtitle(lang),
                                        onchange: {
                                            let lang = lang.clone();
                                            move |_| {
                                                update_row(rows, index, |row| row.choice.toggle_subtitle(&lang));
                                            }
                                        },
                                    }
                                    "{lang.label()}"
                                }
                            }
                        }
                    }
                    label { class: "option",
                        input {
                            r#type: "checkbox",
                            disabled: disabled || choice.subtitles.is_empty(),
                            checked: choice.embed_subs,
                            onchange: move |event| {
                                let on = event.checked();
                                update_row(rows, index, |row| row.choice.embed_subs = on);
                            },
                        }
                        "Embed in file"
                    }
                }
            }
        }
        if let Some(hint) = hint {
            p { class: "check-meta", "{hint}" }
        }
        if let Some(entries) = playlist {
            div { class: "playlist",
                label { class: "playlist-all",
                    input {
                        r#type: "checkbox",
                        disabled,
                        checked: choice.all_picked(),
                        onchange: move |event| {
                            let on = event.checked();
                            update_row(rows, index, |row| row.choice.set_all(on));
                        },
                    }
                    "Select all"
                }
                for (position , entry) in entries.into_iter().enumerate() {
                    label { class: "playlist-entry", key: "{position}",
                        input {
                            r#type: "checkbox",
                            disabled,
                            checked: choice.picked.get(position).copied().unwrap_or(false),
                            onchange: move |event| {
                                let on = event.checked();
                                update_row(
                                    rows,
                                    index,
                                    |row| {
                                        if let Some(flag) = row.choice.picked.get_mut(position) {
                                            *flag = on;
                                        }
                                    },
                                );
                            },
                        }
                        span { class: "check-title", "{entry.title}" }
                    }
                }
            }
        }
    }
}
