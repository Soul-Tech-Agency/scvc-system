use std::error::Error;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use rand::TryRng;
use rand::rngs::SysRng;
use sha2::{Digest, Sha256};
use shared_kernel::{RepositoryError, UseCaseError};
use subtle::ConstantTimeEq;

const CODE_SPACE: u32 = 1_000_000;
const CODE_LENGTH: usize = 6;
const SECRET_BYTES: usize = 32;
const SECRET_LENGTH: usize = 43;

pub(crate) fn generate_code() -> Result<String, UseCaseError> {
    let zone = u32::MAX - u32::MAX % CODE_SPACE;
    loop {
        let value = SysRng.try_next_u32().map_err(unexpected)?;
        if value < zone {
            return Ok(format!("{:06}", value % CODE_SPACE));
        }
    }
}

pub(crate) fn is_code_format(code: &str) -> bool {
    code.len() == CODE_LENGTH && code.bytes().all(|byte| byte.is_ascii_digit())
}

pub(crate) fn is_secret_format(value: &str) -> bool {
    value.len() == SECRET_LENGTH
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

pub(crate) fn generate_secret() -> Result<String, UseCaseError> {
    let mut bytes = [0u8; SECRET_BYTES];
    SysRng.try_fill_bytes(&mut bytes).map_err(unexpected)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

pub(crate) fn hash_code(key: &[u8], code: &str) -> Result<String, UseCaseError> {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key).map_err(unexpected)?;
    mac.update(code.as_bytes());
    Ok(hex(&mac.finalize().into_bytes()))
}

pub(crate) fn hash_secret(value: &str) -> String {
    hex(&Sha256::digest(value.as_bytes()))
}

pub(crate) fn same(left: &str, right: &str) -> bool {
    left.as_bytes().ct_eq(right.as_bytes()).into()
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    text
}

fn unexpected<E: Error + Send + Sync + 'static>(error: E) -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Unexpected(Box::new(error)))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn code_has_six_digits() {
        for _ in 0..200 {
            let code = generate_code().unwrap();
            assert!(is_code_format(&code), "{code}");
        }
    }

    #[test]
    fn codes_vary() {
        let codes: HashSet<String> = (0..50).map(|_| generate_code().unwrap()).collect();

        assert!(codes.len() > 40);
    }

    #[test]
    fn code_format_rejects_anything_but_six_digits() {
        assert!(is_code_format("012345"));
        assert!(!is_code_format("12345"));
        assert!(!is_code_format("1234567"));
        assert!(!is_code_format("12345a"));
        assert!(!is_code_format("١٢٣٤٥٦"));
    }

    #[test]
    fn secret_is_32_bytes_in_base64url() {
        let secret = generate_secret().unwrap();

        assert_eq!(URL_SAFE_NO_PAD.decode(&secret).unwrap().len(), 32);
        assert!(!secret.contains('.'));
        assert_ne!(secret, generate_secret().unwrap());
    }

    #[test]
    fn secret_format_accepts_only_generated_secrets() {
        assert!(is_secret_format(&generate_secret().unwrap()));
        assert!(!is_secret_format(""));
        assert!(!is_secret_format(&"a".repeat(42)));
        assert!(!is_secret_format(&format!("{}=", "a".repeat(42))));
        assert!(!is_secret_format(&"a".repeat(44)));
    }

    #[test]
    fn hash_code_is_hmac_sha256_in_hex() {
        let hash = hash_code(b"key", "The quick brown fox jumps over the lazy dog").unwrap();

        assert_eq!(
            hash,
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
        );
    }

    #[test]
    fn hash_code_depends_on_the_key() {
        assert_ne!(
            hash_code(b"one", "123456").unwrap(),
            hash_code(b"two", "123456").unwrap()
        );
    }

    #[test]
    fn hash_secret_is_sha256_in_hex() {
        assert_eq!(
            hash_secret("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn same_compares_whole_values() {
        assert!(same("abc", "abc"));
        assert!(!same("abc", "abd"));
        assert!(!same("abc", "abcd"));
    }
}
