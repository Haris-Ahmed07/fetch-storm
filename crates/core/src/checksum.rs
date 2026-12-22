//! Checksums that a user can attach to a download, and file hashing.

use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use thiserror::Error;

const MD5_HEX_LEN: usize = 32;
const SHA1_HEX_LEN: usize = 40;
const SHA256_HEX_LEN: usize = 64;
const READ_CHUNK: usize = 64 * 1024;

/// Which hash function a checksum uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HashKind {
    /// MD5, 32 hex digits.
    Md5,
    /// SHA-1, 40 hex digits.
    Sha1,
    /// SHA-256, 64 hex digits.
    Sha256,
}

impl HashKind {
    const ALL: [HashKind; 3] = [HashKind::Md5, HashKind::Sha1, HashKind::Sha256];

    /// Returns the lower case name used in the `kind:hex` text form.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            HashKind::Md5 => "md5",
            HashKind::Sha1 => "sha1",
            HashKind::Sha256 => "sha256",
        }
    }

    /// Returns the number of hex digits of a digest.
    fn hex_len(self) -> usize {
        match self {
            HashKind::Md5 => MD5_HEX_LEN,
            HashKind::Sha1 => SHA1_HEX_LEN,
            HashKind::Sha256 => SHA256_HEX_LEN,
        }
    }

    /// Finds a hash function by name, ignoring case.
    fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.name().eq_ignore_ascii_case(name))
    }

    /// Finds the hash function whose digest has `len` hex digits.
    fn from_hex_len(len: usize) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.hex_len() == len)
    }
}

/// Why a checksum text was refused. The message is shown next to the input field.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ChecksumError {
    /// The digest is empty or has a character that is not a hex digit.
    #[error("The checksum must be hex digits, like sha256:<hex> or a bare hex string.")]
    NotHex,
    /// The text before `:` names no supported hash function.
    #[error("Unknown checksum type \"{0}\". Use md5, sha1 or sha256.")]
    UnknownType(String),
    /// A bare digest has a length that fits no supported hash function.
    #[error("A hex string of {0} digits is not md5 (32), sha1 (40) or sha256 (64).")]
    UnknownLength(usize),
    /// A prefixed digest has the wrong length for its hash function.
    #[error("A {kind} checksum has {expected} hex digits, not {actual}.")]
    WrongLength {
        kind: &'static str,
        expected: usize,
        actual: usize,
    },
}

/// A wanted hash of a file: the hash function and the lower case hex digest.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Checksum {
    kind: HashKind,
    hex: String,
}

impl Checksum {
    /// Parses `sha256:<hex>`, `md5:<hex>`, `sha1:<hex>`, or bare hex where the
    /// length tells the type. Surrounding spaces and upper case digits are accepted.
    ///
    /// # Errors
    ///
    /// Returns [`ChecksumError`] when the digest is not hex, the type is unknown,
    /// or the length does not fit the type.
    pub fn parse(input: &str) -> Result<Self, ChecksumError> {
        let input = input.trim();
        // An explicit `kind:` prefix wins. Bare hex is typed by its length below.
        let (kind, digits) = match input.split_once(':') {
            Some((name, digits)) => {
                let kind = HashKind::from_name(name.trim())
                    .ok_or_else(|| ChecksumError::UnknownType(name.trim().to_owned()))?;
                (Some(kind), digits.trim())
            }
            None => (None, input),
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ChecksumError::NotHex);
        }
        let kind = match kind {
            Some(kind) if kind.hex_len() == digits.len() => kind,
            Some(kind) => {
                return Err(ChecksumError::WrongLength {
                    kind: kind.name(),
                    expected: kind.hex_len(),
                    actual: digits.len(),
                })
            }
            None => HashKind::from_hex_len(digits.len())
                .ok_or(ChecksumError::UnknownLength(digits.len()))?,
        };
        Ok(Self {
            kind,
            hex: digits.to_ascii_lowercase(),
        })
    }

    /// Returns the hash function of the checksum.
    #[must_use]
    pub fn kind(&self) -> HashKind {
        self.kind
    }

    /// Returns the lower case hex digest.
    #[must_use]
    pub fn hex(&self) -> &str {
        &self.hex
    }

    /// Hashes the file and compares the digest with this checksum.
    ///
    /// Reads the whole file, so call it from `spawn_blocking` in async code.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when the file cannot be opened or read.
    pub fn matches_file(&self, path: &Path) -> io::Result<bool> {
        Ok(hash_file(path, self.kind)? == self.hex)
    }
}

/// Formats the stored form, `kind:hex`, which [`Checksum::parse`] reads back.
impl fmt::Display for Checksum {
    /// Writes the kind and the hex digest.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.kind.name(), self.hex)
    }
}

/// Returns the lower case hex digest of a file.
///
/// Reads the whole file, so call it from `spawn_blocking` in async code.
///
/// # Errors
///
/// Returns an I/O error when the file cannot be opened or read.
pub fn hash_file(path: &Path, kind: HashKind) -> io::Result<String> {
    let file = File::open(path)?;
    match kind {
        HashKind::Md5 => digest_reader::<Md5>(file),
        HashKind::Sha1 => digest_reader::<Sha1>(file),
        HashKind::Sha256 => digest_reader::<Sha256>(file),
    }
}

/// Hashes everything from `reader` and returns the lower case hex digest.
///
/// # Errors
///
/// Returns an I/O error when reading fails.
fn digest_reader<D: Digest>(mut reader: impl Read) -> io::Result<String> {
    let mut hasher = D::new();
    let mut buffer = vec![0u8; READ_CHUNK];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MD5_ABC: &str = "900150983cd24fb0d6963f7d28e17f72";
    const SHA1_ABC: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";
    const SHA256_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn abc_file() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("abc.bin");
        std::fs::write(&path, b"abc").expect("write");
        (dir, path)
    }

    #[test]
    fn a_prefix_picks_the_type() {
        for (text, kind) in [
            (format!("md5:{MD5_ABC}"), HashKind::Md5),
            (format!("sha1:{SHA1_ABC}"), HashKind::Sha1),
            (format!("sha256:{SHA256_ABC}"), HashKind::Sha256),
        ] {
            let checksum = Checksum::parse(&text).expect(&text);
            assert_eq!(checksum.kind(), kind);
            assert_eq!(checksum.to_string(), text);
        }
    }

    #[test]
    fn bare_hex_is_typed_by_its_length() {
        assert_eq!(Checksum::parse(MD5_ABC).expect("md5").kind(), HashKind::Md5);
        assert_eq!(
            Checksum::parse(SHA1_ABC).expect("sha1").kind(),
            HashKind::Sha1
        );
        assert_eq!(
            Checksum::parse(SHA256_ABC).expect("sha256").kind(),
            HashKind::Sha256
        );
    }

    #[test]
    fn case_and_spaces_are_normalised() {
        let checksum =
            Checksum::parse(&format!("  SHA256: {}  ", SHA256_ABC.to_uppercase())).expect("parse");
        assert_eq!(checksum.hex(), SHA256_ABC);
    }

    #[test]
    fn bad_input_is_refused_with_a_clear_reason() {
        assert_eq!(Checksum::parse(""), Err(ChecksumError::NotHex));
        assert_eq!(Checksum::parse("sha256:"), Err(ChecksumError::NotHex));
        assert_eq!(Checksum::parse(&"g".repeat(64)), Err(ChecksumError::NotHex));
        assert_eq!(
            Checksum::parse(&format!("sha256:{}", &SHA256_ABC[..63])),
            Err(ChecksumError::WrongLength {
                kind: "sha256",
                expected: 64,
                actual: 63
            })
        );
        assert_eq!(
            Checksum::parse(&format!("md5:{SHA1_ABC}")),
            Err(ChecksumError::WrongLength {
                kind: "md5",
                expected: 32,
                actual: 40
            })
        );
        assert_eq!(
            Checksum::parse(&format!("crc32:{}", "a".repeat(8))),
            Err(ChecksumError::UnknownType("crc32".to_owned()))
        );
        assert_eq!(
            Checksum::parse(&"a".repeat(33)),
            Err(ChecksumError::UnknownLength(33))
        );
        assert!(Checksum::parse("a:b:c").is_err());
    }

    #[test]
    fn files_are_hashed_with_every_function() {
        let (_dir, path) = abc_file();
        assert_eq!(hash_file(&path, HashKind::Md5).expect("md5"), MD5_ABC);
        assert_eq!(hash_file(&path, HashKind::Sha1).expect("sha1"), SHA1_ABC);
        assert_eq!(
            hash_file(&path, HashKind::Sha256).expect("sha256"),
            SHA256_ABC
        );
    }

    #[test]
    fn a_checksum_matches_only_its_file() {
        let (_dir, path) = abc_file();
        let right = Checksum::parse(SHA256_ABC).expect("parse");
        let wrong = Checksum::parse(&"0".repeat(64)).expect("parse");
        assert!(right.matches_file(&path).expect("hash"));
        assert!(!wrong.matches_file(&path).expect("hash"));
    }

    #[test]
    fn a_missing_file_is_an_io_error() {
        let (dir, _) = abc_file();
        let missing = dir.path().join("none");
        assert!(hash_file(&missing, HashKind::Sha256).is_err());
    }
}
