use std::fmt;
use std::sync::Arc;

use shared_kernel::DomainError;

const MIN_SECRET_BYTES: usize = 32;

#[derive(Clone)]
pub struct AuthConfig {
    code_secret: Arc<[u8]>,
    log_codes: bool,
}

impl AuthConfig {
    pub fn new(code_secret: Vec<u8>, log_codes: bool) -> Result<Self, DomainError> {
        if code_secret.len() < MIN_SECRET_BYTES {
            return Err(DomainError::invalid(
                "code_secret",
                "O segredo dos códigos precisa ter pelo menos 32 bytes.",
            ));
        }
        Ok(Self {
            code_secret: code_secret.into(),
            log_codes,
        })
    }

    pub(crate) fn code_secret(&self) -> &[u8] {
        &self.code_secret
    }

    pub(crate) fn log_codes(&self) -> bool {
        self.log_codes
    }
}

impl fmt::Debug for AuthConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthConfig")
            .field("code_secret", &"[redacted]")
            .field("log_codes", &self.log_codes)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_the_secret() {
        let config =
            AuthConfig::new(b"super-secret-value-0123456789abcdef".to_vec(), true).unwrap();

        let output = format!("{config:?}");

        assert!(output.contains("[redacted]"));
        assert!(!output.contains("super-secret"));
    }

    #[test]
    fn rejects_a_secret_shorter_than_32_bytes() {
        assert!(AuthConfig::new(vec![7; 31], false).is_err());
        assert!(AuthConfig::new(vec![7; 32], false).is_ok());
    }
}
