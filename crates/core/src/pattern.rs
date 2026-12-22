//! Batch links: `[001-200]`, `[1-20]` and `[a-z]` ranges inside a link.

use std::collections::HashSet;

use thiserror::Error;

use crate::check::parse_links;

/// Why a pattern was refused. The message is shown under the links box.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PatternError {
    /// A range starts after its end.
    #[error("The range [{0}] counts backwards. Write the smaller value first.")]
    Reversed(String),
    /// A range bound does not fit in `u64`.
    #[error("The range [{0}] has a number that is too large.")]
    NumberTooLarge(String),
    /// The expansion produces more than `max` links.
    #[error("These links make more than {max} links. Use smaller ranges.")]
    TooMany { max: usize },
}

/// Expands the links box: one link per line, ranges expanded, repeats dropped.
///
/// # Errors
///
/// Returns [`PatternError`] when a range counts backwards, a bound is too large,
/// or the result holds more than `max` links.
pub fn expand_links(text: &str, max: usize) -> Result<Vec<String>, PatternError> {
    let mut seen = HashSet::new();
    let mut links = Vec::new();
    for line in parse_links(text) {
        for link in expand_line(&line, max)? {
            if seen.insert(link.clone()) {
                links.push(link);
            }
        }
        if links.len() > max {
            return Err(PatternError::TooMany { max });
        }
    }
    Ok(links)
}

/// One run of a link: fixed text or a range of values.
enum Piece {
    Text(String),
    Range(Range),
}

enum Range {
    /// `width` is the digit count of the start number, so `001` keeps its zeros.
    Numbers {
        start: u64,
        end: u64,
        width: usize,
    },
    Letters {
        start: u8,
        end: u8,
    },
}

impl Range {
    /// A bracket body that is not a range gives `None`, and stays plain text.
    fn parse(body: &str) -> Option<Result<Self, PatternError>> {
        let (from, to) = body.split_once('-')?;
        if is_digits(from) && is_digits(to) {
            return Some(Self::numbers(body, from, to));
        }
        match (single_letter(from), single_letter(to)) {
            (Some(start), Some(end)) if start.is_ascii_lowercase() == end.is_ascii_lowercase() => {
                Some(if start <= end {
                    Ok(Range::Letters { start, end })
                } else {
                    Err(PatternError::Reversed(body.to_owned()))
                })
            }
            _ => None,
        }
    }

    /// Builds a numeric range from its digit bounds.
    ///
    /// # Errors
    ///
    /// Returns [`PatternError`] when a bound does not fit in `u64` or the range is reversed.
    fn numbers(body: &str, from: &str, to: &str) -> Result<Self, PatternError> {
        let too_large = || PatternError::NumberTooLarge(body.to_owned());
        let start: u64 = from.parse().map_err(|_| too_large())?;
        let end: u64 = to.parse().map_err(|_| too_large())?;
        if start > end {
            return Err(PatternError::Reversed(body.to_owned()));
        }
        Ok(Range::Numbers {
            start,
            end,
            width: from.len(),
        })
    }

    /// Returns how many values the range holds, saturating at `u64::MAX`.
    fn len(&self) -> u64 {
        match self {
            // Saturates for a range of all of `u64`, which the size check rejects anyway.
            Range::Numbers { start, end, .. } => (end - start).saturating_add(1),
            Range::Letters { start, end } => u64::from(end - start) + 1,
        }
    }

    /// Returns every value of the range as text, zero padded for numbers.
    fn values(&self) -> Vec<String> {
        match self {
            Range::Numbers { start, end, width } => (*start..=*end)
                .map(|number| format!("{number:0width$}"))
                .collect(),
            Range::Letters { start, end } => (*start..=*end)
                .map(|byte| char::from(byte).to_string())
                .collect(),
        }
    }
}

/// Returns `true` for a non-empty run of ASCII digits.
fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// Returns the byte of a one-letter text, or `None`.
fn single_letter(text: &str) -> Option<u8> {
    match text.as_bytes() {
        [letter] if letter.is_ascii_alphabetic() => Some(*letter),
        _ => None,
    }
}

/// Split a link into text and ranges. A bracket that is not a valid range, or has
/// no closing bracket, is kept as text.
///
/// # Errors
///
/// Returns [`PatternError`] when a range is reversed or too large.
fn split_pieces(link: &str) -> Result<Vec<Piece>, PatternError> {
    let mut pieces = Vec::new();
    let mut text = String::new();
    let mut rest = link;
    while let Some(open) = rest.find('[') {
        text.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        // A bracket without a valid range body stays plain text.
        let range = after
            .find(']')
            .and_then(|close| Range::parse(&after[..close]).map(|range| (close, range)));
        match range {
            Some((close, range)) => {
                if !text.is_empty() {
                    pieces.push(Piece::Text(std::mem::take(&mut text)));
                }
                pieces.push(Piece::Range(range?));
                rest = &after[close + 1..];
            }
            None => {
                text.push('[');
                rest = after;
            }
        }
    }
    text.push_str(rest);
    if !text.is_empty() {
        pieces.push(Piece::Text(text));
    }
    Ok(pieces)
}

/// Expands one line into its links. The size is checked before anything is built.
///
/// # Errors
///
/// Returns [`PatternError`] when a range is invalid or the line expands to more than `max` links.
fn expand_line(line: &str, max: usize) -> Result<Vec<String>, PatternError> {
    let pieces = split_pieces(line)?;
    // Count first, so a huge range fails before any link is built.
    let too_many = PatternError::TooMany { max };
    let limit = u64::try_from(max).unwrap_or(u64::MAX);
    let mut total: u64 = 1;
    for piece in &pieces {
        if let Piece::Range(range) = piece {
            total = total.checked_mul(range.len()).ok_or(too_many.clone())?;
            if total > limit {
                return Err(too_many);
            }
        }
    }
    // Build the cross product piece by piece.
    let mut links = vec![String::new()];
    for piece in &pieces {
        match piece {
            Piece::Text(text) => links.iter_mut().for_each(|link| link.push_str(text)),
            Piece::Range(range) => {
                let values = range.values();
                links = links
                    .iter()
                    .flat_map(|link| values.iter().map(move |value| format!("{link}{value}")))
                    .collect();
            }
        }
    }
    Ok(links)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX: usize = 1000;

    fn expand(text: &str) -> Vec<String> {
        expand_links(text, MAX).expect("expand")
    }

    #[test]
    fn a_plain_link_stays_as_it_is() {
        assert_eq!(expand("https://a.com/x.zip"), ["https://a.com/x.zip"]);
        assert!(expand("").is_empty());
    }

    #[test]
    fn zero_padding_follows_the_start_number() {
        let links = expand("https://a.com/f[001-200].jpg");
        assert_eq!(links.len(), 200);
        assert_eq!(links[0], "https://a.com/f001.jpg");
        assert_eq!(links[8], "https://a.com/f009.jpg");
        assert_eq!(links[99], "https://a.com/f100.jpg");
        assert_eq!(links[199], "https://a.com/f200.jpg");
    }

    #[test]
    fn a_start_without_zeros_adds_no_padding() {
        let links = expand("a[1-20]");
        assert_eq!(links.len(), 20);
        assert_eq!(links[0], "a1");
        assert_eq!(links[19], "a20");
        assert_eq!(expand("a[08-11]"), ["a08", "a09", "a10", "a11"]);
        assert_eq!(expand("a[0-2]"), ["a0", "a1", "a2"]);
    }

    #[test]
    fn letters_expand_in_both_cases() {
        let lower = expand("x[a-z]");
        assert_eq!(lower.len(), 26);
        assert_eq!((lower[0].as_str(), lower[25].as_str()), ("xa", "xz"));
        assert_eq!(expand("x[A-C]"), ["xA", "xB", "xC"]);
        assert_eq!(expand("x[c-c]"), ["xc"]);
    }

    #[test]
    fn several_ranges_make_a_product_with_the_last_one_fastest() {
        assert_eq!(expand("p[1-2]-[a-b]"), ["p1-a", "p1-b", "p2-a", "p2-b"]);
        assert_eq!(expand("[1-2][1-2][1-2]").len(), 8);
    }

    #[test]
    fn lines_are_expanded_one_by_one_and_repeats_dropped() {
        assert_eq!(expand("a[1-2]\n\n  b  \na2\nb"), ["a1", "a2", "b"]);
    }

    #[test]
    fn reversed_ranges_are_rejected() {
        assert_eq!(
            expand_links("a[20-1]", MAX),
            Err(PatternError::Reversed("20-1".to_owned()))
        );
        assert_eq!(
            expand_links("a[z-a]", MAX),
            Err(PatternError::Reversed("z-a".to_owned()))
        );
        // The error shows even when the bad range is not the first one.
        assert!(expand_links("a[1-2][9-3]", MAX).is_err());
    }

    #[test]
    fn malformed_brackets_stay_as_text() {
        for link in [
            "a[1-]",
            "a[-5]",
            "a[abc]",
            "a[]",
            "a[a-Z]",
            "a[ab-cd]",
            "a[1-2-3]",
            "a[1-b]",
            "a[1-2",
            "a]1-2[",
            "http://[::1]:8080/f",
            "a[[x]",
        ] {
            assert_eq!(expand(link), [link], "{link}");
        }
    }

    #[test]
    fn a_valid_range_next_to_a_stray_bracket_still_expands() {
        assert_eq!(expand("a[[1-2]"), ["a[1", "a[2"]);
        assert_eq!(expand("[x]b[1-2]"), ["[x]b1", "[x]b2"]);
    }

    #[test]
    fn the_cap_allows_exactly_the_maximum() {
        assert_eq!(
            expand_links("a[1-1000]", MAX).expect("at the cap").len(),
            1000
        );
        assert_eq!(
            expand_links("a[1-1001]", MAX),
            Err(PatternError::TooMany { max: MAX })
        );
    }

    #[test]
    fn the_cap_counts_the_product_not_each_range() {
        assert_eq!(
            expand_links("a[1-40][1-40]", MAX),
            Err(PatternError::TooMany { max: MAX })
        );
        assert_eq!(expand_links("a[1-10][1-10]", MAX).expect("ok").len(), 100);
    }

    #[test]
    fn the_cap_counts_all_lines_together() {
        assert_eq!(
            expand_links("a[1-600]\nb[1-600]", MAX),
            Err(PatternError::TooMany { max: MAX })
        );
    }

    #[test]
    fn huge_ranges_fail_before_anything_is_built() {
        assert_eq!(
            expand_links("a[1-99999999999999999999]", MAX),
            Err(PatternError::NumberTooLarge(
                "1-99999999999999999999".to_owned()
            ))
        );
        assert_eq!(
            expand_links("a[0-18446744073709551615]", MAX),
            Err(PatternError::TooMany { max: MAX })
        );
        assert_eq!(
            expand_links(&"[0-4294967295]".repeat(4), MAX),
            Err(PatternError::TooMany { max: MAX })
        );
    }
}
