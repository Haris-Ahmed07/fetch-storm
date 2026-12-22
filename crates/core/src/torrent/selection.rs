//! Which files of a torrent the user wants, and how that choice is stored.

/// Returns the indexes of the checked files, in torrent order.
#[must_use]
pub fn selected_indexes(checked: &[bool]) -> Vec<usize> {
    checked
        .iter()
        .enumerate()
        .filter(|(_, &on)| on)
        .map(|(index, _)| index)
        .collect()
}

/// Encodes indexes as text for one database column, for example `0,2,5`.
pub fn encode_indexes(indexes: &[usize]) -> String {
    indexes
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// Decodes text made by `encode_indexes`. Returns `None` if any part is not a number.
#[must_use]
pub fn decode_indexes(text: &str) -> Option<Vec<usize>> {
    if text.is_empty() {
        return Some(Vec::new());
    }
    text.split(',').map(|part| part.parse().ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_boxes_become_file_indexes() {
        assert_eq!(selected_indexes(&[true, false, true, true]), [0, 2, 3]);
        assert!(selected_indexes(&[false, false]).is_empty());
        assert!(selected_indexes(&[]).is_empty());
    }

    #[test]
    fn indexes_survive_the_text_round_trip() {
        for indexes in [vec![], vec![0], vec![0, 2, 11]] {
            assert_eq!(decode_indexes(&encode_indexes(&indexes)), Some(indexes));
        }
        assert_eq!(decode_indexes("1,x"), None);
        assert_eq!(decode_indexes("1,,2"), None);
        assert_eq!(decode_indexes("-1"), None);
    }
}
