use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use shared_kernel::DomainError;
use subtle::ConstantTimeEq;

pub const SECRET_BYTES: usize = 32;
const LAST_CHARACTERS: usize = 4;

pub(crate) fn same(left: &str, right: &str) -> bool {
    left.as_bytes().ct_eq(right.as_bytes()).into()
}

#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn generate<E>(fill: impl FnOnce(&mut [u8]) -> Result<(), E>) -> Result<Self, E> {
        let mut bytes = [0u8; SECRET_BYTES];
        fill(&mut bytes)?;
        Ok(Self(URL_SAFE_NO_PAD.encode(bytes)))
    }

    /// A secret that came back from outside: only the exact writing `generate` gives.
    pub fn parse(value: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(value).ok()?;
        (bytes.len() == SECRET_BYTES).then(|| Self(value.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn hash(&self) -> SecretHash {
        SecretHash::of(&self.0)
    }

    pub fn last_four(&self) -> &str {
        let start = self.0.len().saturating_sub(LAST_CHARACTERS);
        self.0.get(start..).unwrap_or_default()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(..)")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretHash(String);

impl SecretHash {
    pub fn of(value: &str) -> Self {
        Self(hex::encode(Sha256::digest(value.as_bytes())))
    }

    pub fn restore(value: &str) -> Result<Self, DomainError> {
        if value.len() == 64
            && value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            Ok(Self(value.to_string()))
        } else {
            Err(DomainError::Invalid {
                field: "secret_hash",
                message: "Hash inválido.".to_string(),
            })
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn matches(&self, value: &str) -> bool {
        same(&Self::of(value).0, &self.0)
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use super::*;

    fn secret(byte: u8) -> Secret {
        Secret::generate(|bytes| {
            bytes.fill(byte);
            Ok::<_, Infallible>(())
        })
        .unwrap()
    }

    #[test]
    fn is_32_bytes_in_base64url_without_padding() {
        let secret = secret(0xff);

        assert_eq!(secret.as_str().len(), 43);
        assert!(
            secret
                .as_str()
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        );
    }

    #[test]
    fn a_failing_random_source_gives_no_secret() {
        assert_eq!(
            Secret::generate(|_| Err("no randomness")).err(),
            Some("no randomness")
        );
    }

    #[test]
    fn parses_only_what_generate_writes() {
        let text = secret(0xab).as_str().to_string();

        assert_eq!(Secret::parse(&text), Some(secret(0xab)));
        for malformed in [
            String::new(),
            "=".repeat(43),
            text[1..].to_string(),
            format!("{text}A"),
            format!("{text}="),
            format!("{} ", &text[..42]),
            format!("{}t", &text[..42]),
            format!("+{}", &text[1..]),
        ] {
            assert_eq!(Secret::parse(&malformed), None, "{malformed}");
        }
    }

    #[test]
    fn last_four_are_the_last_four_characters() {
        let secret = secret(0xab);
        let text = secret.as_str();

        assert_eq!(secret.last_four(), &text[text.len() - 4..]);
    }

    #[test]
    fn the_hash_is_the_hex_sha256_of_the_text() {
        assert_eq!(
            SecretHash::of("abc").as_str(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn the_hash_matches_only_its_own_secret() {
        let hash = secret(1).hash();

        assert!(hash.matches(secret(1).as_str()));
        assert!(!hash.matches(secret(2).as_str()));
        assert!(!hash.matches(""));
    }

    #[test]
    fn restores_only_a_lowercase_hex_sha256() {
        let hash = SecretHash::of("abc");

        assert_eq!(SecretHash::restore(hash.as_str()).unwrap(), hash);
        assert!(SecretHash::restore("abc").is_err());
        assert!(SecretHash::restore(&hash.as_str().to_uppercase()).is_err());
    }

    #[test]
    fn debug_hides_the_secret() {
        assert_eq!(format!("{:?}", secret(1)), "Secret(..)");
    }

    #[test]
    fn same_compares_whole_values() {
        assert!(same("abc", "abc"));
        assert!(!same("abc", "abd"));
        assert!(!same("abc", "ab"));
    }
}
