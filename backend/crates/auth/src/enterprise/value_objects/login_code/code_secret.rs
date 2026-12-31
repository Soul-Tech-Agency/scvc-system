use std::fmt;

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use shared_kernel::DomainError;

use super::code::Code;
use crate::enterprise::value_objects::secret::same;

const MIN_BYTES: usize = 32;
const DUMMY_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[cfg(test)]
thread_local! {
    static DUMMY_COMPARISONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Clone)]
pub struct CodeSecret(Hmac<Sha256>);

impl CodeSecret {
    pub fn new(secret: &[u8]) -> Result<Self, DomainError> {
        let invalid = || DomainError::Invalid {
            field: "code_secret",
            message: "O segredo dos códigos deve ter pelo menos 32 bytes.".to_string(),
        };

        if secret.len() < MIN_BYTES {
            return Err(invalid());
        }
        Hmac::<Sha256>::new_from_slice(secret)
            .map(Self)
            .map_err(|_| invalid())
    }

    pub fn hash(&self, code: &Code) -> String {
        self.keyed_hash(code.as_str())
    }

    /// The hash that stands for `value` in the counts of the login. A code is 6 digits and never
    /// has a line break, so its hash and a key never meet.
    pub fn key(&self, label: &str, value: &str) -> String {
        self.keyed_hash(&format!("{label}\n{value}"))
    }

    fn keyed_hash(&self, text: &str) -> String {
        let mut mac = self.0.clone();
        mac.update(text.as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }

    pub fn matches(&self, input: &str, hash: &str) -> bool {
        Code::parse(input).is_some_and(|code| same(&self.hash(&code), hash))
    }

    pub fn matches_dummy(&self, input: &str) -> bool {
        #[cfg(test)]
        DUMMY_COMPARISONS.set(DUMMY_COMPARISONS.get() + 1);
        self.matches(input, DUMMY_HASH)
    }

    #[cfg(test)]
    pub fn dummy_comparisons() -> usize {
        DUMMY_COMPARISONS.get()
    }
}

impl fmt::Debug for CodeSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("CodeSecret(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret(byte: u8) -> CodeSecret {
        CodeSecret::new(&[byte; 32]).unwrap()
    }

    fn code(text: &str) -> Code {
        Code::parse(text).unwrap()
    }

    #[test]
    fn needs_at_least_32_bytes() {
        assert!(matches!(
            CodeSecret::new(&[1; 31]),
            Err(DomainError::Invalid {
                field: "code_secret",
                ..
            })
        ));
        assert!(CodeSecret::new(&[1; 32]).is_ok());
    }

    #[test]
    fn the_hash_is_the_hex_hmac_sha256_of_the_code() {
        let hash = secret(7).hash(&code("123456"));

        assert_eq!(hash.len(), 64);
        assert!(hash.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(hash, "123456");
    }

    #[test]
    fn the_hash_depends_on_the_secret_and_the_code() {
        assert_eq!(
            secret(7).hash(&code("123456")),
            secret(7).hash(&code("123456"))
        );
        assert_ne!(
            secret(7).hash(&code("123456")),
            secret(8).hash(&code("123456"))
        );
        assert_ne!(
            secret(7).hash(&code("123456")),
            secret(7).hash(&code("123457"))
        );
    }

    #[test]
    fn a_key_depends_on_the_secret_the_label_and_the_value() {
        let key = secret(7).key("account", "ana@example.com");

        assert_eq!(key, secret(7).key("account", "ana@example.com"));
        assert_eq!(key.len(), 64);
        for other in [
            secret(8).key("account", "ana@example.com"),
            secret(7).key("address", "ana@example.com"),
            secret(7).key("account", "bia@example.com"),
        ] {
            assert_ne!(key, other);
        }
    }

    #[test]
    fn matches_only_the_code_that_was_hashed() {
        let secret = secret(7);
        let hash = secret.hash(&code("012345"));

        assert!(secret.matches("012345", &hash));
        assert!(secret.matches(" 012345 ", &hash));
        assert!(!secret.matches("012346", &hash));
        assert!(!secret.matches("12345", &hash));
        assert!(!secret.matches("", &hash));
    }

    #[test]
    fn the_dummy_has_the_length_of_a_real_hash_and_matches_no_code() {
        let secret = secret(7);

        assert_eq!(DUMMY_HASH.len(), secret.hash(&code("000000")).len());
        assert!(!secret.matches_dummy("000000"));
        assert!(!secret.matches_dummy("123456"));
    }

    #[test]
    fn debug_hides_the_secret() {
        assert_eq!(format!("{:?}", secret(7)), "CodeSecret(..)");
    }
}
