//! Readable names for language codes.

use super::constants::{LANGUAGE_ALIASES, LANGUAGE_NAMES};

/// Returns the name of a language code, for example `Hindi` for `hi`. A code with a region,
/// such as `pt-BR`, shows as `Portuguese (pt-BR)`. An unknown code is returned as it is.
#[must_use]
pub fn language_name(code: &str) -> String {
    let lookup = |key: &str| {
        LANGUAGE_NAMES
            .iter()
            .find(|(short, _)| short.eq_ignore_ascii_case(key))
            .map(|&(_, name)| name)
    };
    let primary = code.split(['-', '_']).next().unwrap_or(code);
    match lookup(primary) {
        Some(name) if primary == code => name.to_owned(),
        Some(name) => format!("{name} ({code})"),
        None => code.to_owned(),
    }
}

/// Returns the three-letter code that ffmpeg and players read for a language code, for
/// example `spa` for `es` or `eng` for `en-US`. Returns `None` for a language not in the table.
#[must_use]
pub fn iso639_2(code: &str) -> Option<&'static str> {
    let primary = code
        .split(['-', '_'])
        .next()
        .unwrap_or(code)
        .to_ascii_lowercase();
    LANGUAGE_ALIASES
        .iter()
        .find(|group| group.contains(&primary.as_str()))
        .and_then(|group| group.iter().find(|alias| alias.len() == 3))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_codes_get_a_name_and_unknown_ones_keep_the_code() {
        assert_eq!(language_name("hi"), "Hindi");
        assert_eq!(language_name("UR"), "Urdu");
        assert_eq!(language_name("pt-BR"), "Portuguese (pt-BR)");
        assert_eq!(language_name("xx"), "xx");
    }

    #[test]
    fn codes_map_to_three_letter_tags() {
        assert_eq!(iso639_2("en-US"), Some("eng"));
        assert_eq!(iso639_2("es"), Some("spa"));
        assert_eq!(iso639_2("hi"), Some("hin"));
        assert_eq!(iso639_2("zh-Hans"), Some("zho"));
        assert_eq!(iso639_2("xx"), None);
    }
}
