use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use shared_kernel::DomainError;
use subtle::ConstantTimeEq;

pub const SECRET_BYTES: usize = 32;
pub const SECRET_LENGTH: usize = 43;

pub(crate) fn same(left: &[u8], right: &[u8]) -> bool {
    left.ct_eq(right).into()
}

pub fn is_secret_text(value: &str) -> bool {
    value.len() == SECRET_LENGTH
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

#[derive(Clone, PartialEq, Eq)]
pub struct PublishSecret(String);

impl PublishSecret {
    pub fn generate<E>(fill: impl FnOnce(&mut [u8]) -> Result<(), E>) -> Result<Self, E> {
        let mut bytes = [0u8; SECRET_BYTES];
        fill(&mut bytes)?;
        Ok(Self(URL_SAFE_NO_PAD.encode(bytes)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn hash(&self) -> PublishSecretHash {
        PublishSecretHash::of(&self.0)
    }
}

impl fmt::Debug for PublishSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[redacted]")
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct PublishSecretHash(String);

impl PublishSecretHash {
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
                field: "publish_secret_hash",
                message: "Hash inválido.".to_string(),
            })
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn matches(&self, presented: &str) -> bool {
        is_secret_text(presented) && same(Self::of(presented).0.as_bytes(), self.0.as_bytes())
    }
}

impl fmt::Debug for PublishSecretHash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[redacted]")
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use super::*;

    fn secret(byte: u8) -> PublishSecret {
        PublishSecret::generate(|bytes| {
            bytes.fill(byte);
            Ok::<_, Infallible>(())
        })
        .unwrap()
    }

    #[test]
    fn is_32_bytes_in_base64url_without_padding() {
        let secret = secret(0xfb);

        assert_eq!(secret.as_str().len(), SECRET_LENGTH);
        assert!(is_secret_text(secret.as_str()));
    }

    #[test]
    fn a_failing_random_source_gives_no_secret() {
        assert_eq!(
            PublishSecret::generate(|_| Err("no randomness")).err(),
            Some("no randomness")
        );
    }

    #[test]
    fn the_hash_is_the_hex_sha256_of_the_text() {
        assert_eq!(
            PublishSecretHash::of("abc").as_str(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn the_hash_matches_only_the_whole_secret() {
        let first = secret(1);
        let hash = first.hash();
        let text = first.as_str();

        assert!(hash.matches(text));
        assert!(!hash.matches(&text[..42]));
        assert!(!hash.matches(&format!("{text}A")));
        assert!(!hash.matches(""));
        assert!(!hash.matches(secret(2).as_str()));
    }

    #[test]
    fn restores_only_a_lowercase_hex_sha256() {
        let hash = PublishSecretHash::of("abc");

        assert_eq!(PublishSecretHash::restore(hash.as_str()).unwrap(), hash);
        assert!(PublishSecretHash::restore("abc").is_err());
        assert!(PublishSecretHash::restore(&hash.as_str().to_uppercase()).is_err());
    }

    #[test]
    fn debug_hides_the_secret_and_its_hash() {
        let first = secret(1);

        assert_eq!(format!("{first:?}"), "[redacted]");
        assert_eq!(format!("{:?}", first.hash()), "[redacted]");
    }
}
