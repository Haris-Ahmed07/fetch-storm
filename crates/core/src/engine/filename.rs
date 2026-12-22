//! File name selection: reading server-provided names and making them safe.

use std::borrow::Cow;
use std::path::{Component, Path};

use percent_encoding::percent_decode_str;
use reqwest::Url;

use super::constants::{
    FALLBACK_NAME, FORBIDDEN_CHARS, MAX_EXTENSION_BYTES, MAX_NAME_BYTES, RESERVED_STEMS,
};
use super::error::EngineError;

/// Picks a safe file name from the server hint, then the URL, then a fixed fallback.
pub(super) fn resolve_file_name(disposition: Option<&str>, url: &Url) -> String {
    disposition
        .and_then(parse_content_disposition)
        .and_then(|name| sanitize_file_name(&name))
        .or_else(|| name_from_url(url).and_then(|name| sanitize_file_name(&name)))
        .unwrap_or_else(|| FALLBACK_NAME.to_owned())
}

/// Reads `filename*` (preferred) or `filename` from a `Content-Disposition` value.
pub(super) fn parse_content_disposition(value: &str) -> Option<String> {
    let mut plain = None;
    let mut extended = None;
    // The first part is the disposition type, such as `attachment`.
    for param in split_params(value).into_iter().skip(1) {
        let Some((key, val)) = param.split_once('=') else {
            continue;
        };
        let val = val.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "filename*" => extended = decode_extended_value(val),
            "filename" => plain = Some(unquote(val)),
            _ => {}
        }
    }
    extended.or(plain)
}

/// Splits on `;` but not inside quotes.
fn split_params(value: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut in_quotes = false;
    let mut escaped = false;
    let mut start = 0;
    for (index, ch) in value.char_indices() {
        match ch {
            '\\' if in_quotes => escaped = !escaped,
            '"' if !escaped => in_quotes = !in_quotes,
            ';' if !in_quotes => {
                parts.push(&value[start..index]);
                start = index + 1;
            }
            _ => escaped = false,
        }
    }
    parts.push(&value[start..]);
    parts
}

/// Removes surrounding quotes and backslash escapes from a header value.
fn unquote(value: &str) -> String {
    let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) else {
        return value.to_owned();
    };
    let mut out = String::with_capacity(inner.len());
    let mut escaped = false;
    for ch in inner.chars() {
        if ch == '\\' && !escaped {
            escaped = true;
        } else {
            escaped = false;
            out.push(ch);
        }
    }
    out
}

/// Decodes an RFC 5987 value such as `UTF-8''percent%20encoded`. Other charsets are ignored.
fn decode_extended_value(value: &str) -> Option<String> {
    let mut parts = value.splitn(3, '\'');
    let charset = parts.next()?;
    let _language = parts.next()?;
    let encoded = parts.next()?;
    if !charset.eq_ignore_ascii_case("utf-8") {
        return None;
    }
    percent_decode_str(encoded)
        .decode_utf8()
        .ok()
        .map(Cow::into_owned)
}

/// Returns the percent-decoded last path segment of `url`, if it has one.
pub(super) fn name_from_url(url: &Url) -> Option<String> {
    let segment = url.path_segments()?.next_back()?;
    if segment.is_empty() {
        return None;
    }
    Some(percent_decode_str(segment).decode_utf8_lossy().into_owned())
}

/// Makes a name that is safe on Linux and Windows. `None` if nothing usable is left.
pub(super) fn sanitize_file_name(raw: &str) -> Option<String> {
    // Drop any directory part, so "../../etc/passwd" becomes "passwd".
    let base = raw.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || is_format_char(c) || FORBIDDEN_CHARS.contains(&c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    // Leading dots would hide the file, trailing dots and spaces break Windows.
    let trimmed = cleaned.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if trimmed.is_empty() {
        return None;
    }
    Some(cap_length(&avoid_reserved(trimmed)))
}

/// Invisible Unicode format characters (category Cf). They can hide a fake extension
/// or reverse the text direction, so they never belong in a saved file name.
fn is_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
    )
}

/// Prefixes names that Windows reserves for devices.
fn avoid_reserved(name: &str) -> String {
    let stem = name.split('.').next().unwrap_or_default();
    if RESERVED_STEMS.contains(&stem.to_ascii_uppercase().as_str()) {
        format!("_{name}")
    } else {
        name.to_owned()
    }
}

/// Shortens a name to [`MAX_NAME_BYTES`], keeping a short extension.
fn cap_length(name: &str) -> String {
    if name.len() <= MAX_NAME_BYTES {
        return name.to_owned();
    }
    let (stem, extension) = split_extension(name);
    let (stem, extension) = if extension.len() > MAX_EXTENSION_BYTES {
        (name, "")
    } else {
        (stem, extension)
    };
    let stem = truncate_at_boundary(stem, MAX_NAME_BYTES - extension.len());
    format!("{}{extension}", stem.trim_end_matches(['.', ' ']))
}

/// Cuts `text` to at most `max_bytes` without splitting a character.
fn truncate_at_boundary(text: &str, max_bytes: usize) -> &str {
    let mut end = max_bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Splits `name.tar.gz` into `name.tar` and `.gz`. A leading dot is not an extension.
pub(super) fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(index) if index > 0 => name.split_at(index),
        _ => (name, ""),
    }
}

/// Checks that `name` is one plain path component, as a name from `sanitize_file_name` is.
///
/// A second guard against path traversal.
///
/// # Errors
///
/// Returns [`EngineError::UnsafeFileName`] when `name` has a separator, `..` or is empty.
pub(super) fn ensure_plain_name(name: &str) -> Result<(), EngineError> {
    let mut components = Path::new(name).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(EngineError::UnsafeFileName(name.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).expect("valid test url")
    }

    #[test]
    fn reads_plain_and_quoted_filename() {
        assert_eq!(
            parse_content_disposition("attachment; filename=report.pdf").as_deref(),
            Some("report.pdf")
        );
        assert_eq!(
            parse_content_disposition(r#"attachment; filename="my; file.pdf""#).as_deref(),
            Some("my; file.pdf")
        );
        assert_eq!(parse_content_disposition("inline"), None);
    }

    #[test]
    fn extended_filename_wins_over_plain() {
        let value = "attachment; filename=\"fallback.txt\"; filename*=UTF-8''na%C3%AFve%20file.txt";
        assert_eq!(
            parse_content_disposition(value).as_deref(),
            Some("naïve file.txt")
        );
        let other_charset = "attachment; filename=\"a.txt\"; filename*=ISO-8859-1''b.txt";
        assert_eq!(
            parse_content_disposition(other_charset).as_deref(),
            Some("a.txt")
        );
    }

    #[test]
    fn name_order_is_header_then_url_then_fallback() {
        let with_path = url("https://example.com/files/my%20video.mp4?x=1");
        assert_eq!(
            resolve_file_name(Some("attachment; filename=a.zip"), &with_path),
            "a.zip"
        );
        assert_eq!(resolve_file_name(None, &with_path), "my video.mp4");
        assert_eq!(
            resolve_file_name(Some("attachment"), &with_path),
            "my video.mp4"
        );
        assert_eq!(
            resolve_file_name(None, &url("https://example.com/")),
            "download"
        );
        assert_eq!(
            resolve_file_name(
                Some("attachment; filename=\"..\""),
                &url("https://example.com/")
            ),
            "download"
        );
    }

    #[test]
    fn traversal_attempts_lose_their_directories() {
        assert_eq!(
            sanitize_file_name("../../etc/passwd").as_deref(),
            Some("passwd")
        );
        assert_eq!(
            sanitize_file_name(r"..\..\win\system32.dll").as_deref(),
            Some("system32.dll")
        );
        assert_eq!(sanitize_file_name("..").as_deref(), None);
        assert_eq!(sanitize_file_name("dir/").as_deref(), None);
        assert_eq!(sanitize_file_name("..hidden").as_deref(), Some("hidden"));
    }

    #[test]
    fn bad_characters_and_reserved_names_are_fixed() {
        assert_eq!(
            sanitize_file_name("a:b*c?.txt").as_deref(),
            Some("a_b_c_.txt")
        );
        assert_eq!(
            sanitize_file_name("tab\there\u{0}.txt").as_deref(),
            Some("tab_here_.txt")
        );
        assert_eq!(
            sanitize_file_name("trailing. . ").as_deref(),
            Some("trailing")
        );
        assert_eq!(sanitize_file_name("con").as_deref(), Some("_con"));
        assert_eq!(sanitize_file_name("NUL.txt").as_deref(), Some("_NUL.txt"));
        assert_eq!(
            sanitize_file_name("console.txt").as_deref(),
            Some("console.txt")
        );
        assert_eq!(sanitize_file_name("   ").as_deref(), None);
    }

    #[test]
    fn long_names_keep_their_extension() {
        let name = format!("{}.mp4", "a".repeat(400));
        let capped = sanitize_file_name(&name).expect("usable name");
        assert!(capped.len() <= MAX_NAME_BYTES);
        assert!(capped.ends_with(".mp4"));

        let multibyte = "é".repeat(300);
        let capped = sanitize_file_name(&multibyte).expect("usable name");
        assert!(capped.len() <= MAX_NAME_BYTES);
    }

    #[test]
    fn plain_name_check_rejects_paths() {
        assert!(ensure_plain_name("file.txt").is_ok());
        assert!(ensure_plain_name("../file.txt").is_err());
        assert!(ensure_plain_name("a/b").is_err());
        assert!(ensure_plain_name("..").is_err());
        assert!(ensure_plain_name("").is_err());
    }

    #[test]
    fn invisible_format_characters_are_replaced() {
        assert_eq!(
            sanitize_file_name("invoice\u{202E}fdp.exe").as_deref(),
            Some("invoice_fdp.exe")
        );
        assert_eq!(
            sanitize_file_name("a\u{200B}b\u{FEFF}c").as_deref(),
            Some("a_b_c")
        );
        assert_eq!(
            sanitize_file_name("x\u{2066}y\u{2069}z").as_deref(),
            Some("x_y_z")
        );
        assert_eq!(
            sanitize_file_name("caf\u{e9}.txt").as_deref(),
            Some("caf\u{e9}.txt")
        );
    }
}
