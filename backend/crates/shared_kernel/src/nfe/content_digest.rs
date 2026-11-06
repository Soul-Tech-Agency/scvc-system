//! The computed digest of a note's signed content (ADR 0016 Amendment 5, M8; review SEC-M2,
//! SEC-L6, SEC-I5).
//!
//! `ContentDigest` deliberately does **not** implement `PartialEq`: with it, `Option`'s own
//! equality would say two `None` are equal, which a caller could read as "same content". The only
//! comparison is `same_content`, false whenever either side is missing.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;

use super::signature::Hash;

const SHA1: &str = "sha1:";
const SHA256: &str = "sha256:";

/// `"sha1:<base64>"` or `"sha256:<base64>"`: the algorithm of the signature's `DigestMethod` and
/// the digest of the canonical signed `infNFe`, as `read_verified` computed it.
#[derive(Debug, Clone)]
pub struct ContentDigest(String);

impl ContentDigest {
    pub(crate) fn computed(hash: Hash, digest: &[u8]) -> Option<Self> {
        let prefix = match hash {
            Hash::Sha1 => SHA1,
            Hash::Sha256 => SHA256,
            Hash::Sha512 => return None,
        };
        Some(Self(format!("{prefix}{}", BASE64.encode(digest))))
    }

    /// The stored form, `"<algorithm>:<base64>"`.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Reads back a stored value. `None` unless it is a known prefix followed by canonical
    /// base64 of exactly that algorithm's digest length.
    pub fn parse(stored: &str) -> Option<Self> {
        let (prefix, length) = if stored.starts_with(SHA1) {
            (SHA1, 20)
        } else if stored.starts_with(SHA256) {
            (SHA256, 32)
        } else {
            return None;
        };
        let encoded = &stored[prefix.len()..];
        let bytes = BASE64.decode(encoded).ok()?;
        (bytes.len() == length && BASE64.encode(&bytes) == encoded)
            .then(|| Self(stored.to_string()))
    }
}

/// Whether two notes have the same signed content: both digests present and identical,
/// algorithm included. False whenever either side is `None`. Content digested with different
/// algorithms never matches (a conservative "different content").
pub fn same_content(left: Option<&ContentDigest>, right: Option<&ContentDigest>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => left.0 == right.0,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digest(hash: Hash, byte: u8, length: usize) -> ContentDigest {
        ContentDigest::computed(hash, &vec![byte; length]).unwrap()
    }

    #[test]
    fn same_content_is_false_whenever_a_side_is_missing() {
        let one = digest(Hash::Sha1, 1, 20);

        assert!(same_content(Some(&one), Some(&one.clone())));
        assert!(!same_content(None, None));
        assert!(!same_content(Some(&one), None));
        assert!(!same_content(None, Some(&one)));
        assert!(!same_content(Some(&one), Some(&digest(Hash::Sha1, 2, 20))));
    }

    #[test]
    fn the_algorithm_is_part_of_the_value() {
        let sha1 = digest(Hash::Sha1, 7, 20);
        let sha256 = digest(Hash::Sha256, 7, 32);

        assert!(sha1.as_str().starts_with("sha1:"));
        assert!(sha256.as_str().starts_with("sha256:"));
        assert!(!same_content(Some(&sha1), Some(&sha256)));
        assert!(ContentDigest::computed(Hash::Sha512, &[0; 64]).is_none());
    }

    #[test]
    fn a_stored_value_reads_back_only_when_well_formed() {
        let sha1 = digest(Hash::Sha1, 9, 20);
        let sha256 = digest(Hash::Sha256, 9, 32);
        for stored in [&sha1, &sha256] {
            let back = ContentDigest::parse(stored.as_str()).unwrap();
            assert!(same_content(Some(&back), Some(stored)));
        }
        let bare = sha1.as_str().trim_start_matches("sha1:").to_string();
        for bad in [
            "",
            "sha1:",
            bare.as_str(),
            "md5:AAAAAAAAAAAAAAAAAAAAAA==",
            "sha256:AAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            "sha1:*",
            &format!("sha1: {bare}"),
            &format!("SHA1:{bare}"),
        ] {
            assert!(ContentDigest::parse(bad).is_none(), "{bad}");
        }
    }
}
