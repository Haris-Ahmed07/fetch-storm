//! "Refresh link": swap the address of an unfinished download for a new one.

use super::constants::NO_VALIDATOR_WARNING;
use super::error::EngineError;
use super::types::Probe;

/// Accepts the probe of the new link only when it is the same file: the size must
/// match, and so must the validator when both sides have one.
///
/// Returns a warning when the match rests on the size alone.
///
/// # Errors
///
/// Returns [`EngineError::DifferentFile`] when the size or the validator differs.
pub(super) fn verify(
    stored_total: Option<u64>,
    stored_validator: Option<&str>,
    probe: &Probe,
) -> Result<Option<&'static str>, EngineError> {
    let different = |reason: String| Err(EngineError::DifferentFile(reason));
    let (Some(stored), Some(found)) = (stored_total, probe.total_bytes) else {
        return different("the size could not be compared.".to_owned());
    };
    if stored != found {
        return different(format!(
            "its size is {found} bytes, but this download is {stored} bytes."
        ));
    }
    match (stored_validator, probe.validator.as_deref()) {
        (Some(old), Some(new)) if old != new => {
            different("its ETag or Last-Modified differs, so the file changed.".to_owned())
        }
        (Some(_), Some(_)) => Ok(None),
        _ => Ok(Some(NO_VALIDATOR_WARNING)),
    }
}

#[cfg(test)]
mod tests {
    use reqwest::Url;

    use super::*;

    fn probe(total: Option<u64>, validator: Option<&str>) -> Probe {
        Probe {
            final_url: Url::parse("https://example.com/new").expect("url"),
            total_bytes: total,
            accepts_ranges: true,
            file_name: "f".to_owned(),
            validator: validator.map(str::to_owned),
        }
    }

    #[test]
    fn the_same_size_and_validator_is_accepted_quietly() {
        assert_eq!(
            verify(Some(10), Some("\"v1\""), &probe(Some(10), Some("\"v1\""))).expect("ok"),
            None
        );
    }

    #[test]
    fn a_different_size_is_rejected() {
        let error =
            verify(Some(10), Some("\"v1\""), &probe(Some(11), Some("\"v1\""))).expect_err("size");
        assert!(matches!(error, EngineError::DifferentFile(_)));
        assert!(error.to_string().contains("11 bytes"));
    }

    #[test]
    fn an_unknown_size_on_either_side_is_rejected() {
        assert!(verify(None, None, &probe(Some(10), None)).is_err());
        assert!(verify(Some(10), None, &probe(None, None)).is_err());
    }

    #[test]
    fn a_different_validator_is_rejected() {
        let error = verify(Some(10), Some("\"v1\""), &probe(Some(10), Some("\"v2\"")))
            .expect_err("validator");
        assert!(matches!(error, EngineError::DifferentFile(_)));
    }

    #[test]
    fn a_missing_validator_on_either_side_gives_a_warning() {
        let warned = Some(NO_VALIDATOR_WARNING);
        let cases = [(None, None), (Some("\"v1\""), None), (None, Some("\"v1\""))];
        for (old, new) in cases {
            assert_eq!(
                verify(Some(10), old, &probe(Some(10), new)).expect("accepted"),
                warned
            );
        }
    }
}
