use std::fmt;
use std::sync::Arc;

const MIN_SECRET_BYTES: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthConfigError {
    secret_bytes: usize,
}

impl fmt::Display for AuthConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "auth code secret must have at least {MIN_SECRET_BYTES} bytes, got {}",
            self.secret_bytes
        )
    }
}

impl std::error::Error for AuthConfigError {}

#[derive(Clone)]
pub struct AuthConfig {
    code_secret: Arc<[u8]>,
    log_codes: bool,
}

impl AuthConfig {
    pub fn new(code_secret: Vec<u8>, log_codes: bool) -> Result<Self, AuthConfigError> {
        if code_secret.len() < MIN_SECRET_BYTES {
            return Err(AuthConfigError {
                secret_bytes: code_secret.len(),
            });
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
        let error = AuthConfig::new(vec![7; 31], false).unwrap_err();

        assert_eq!(
            error.to_string(),
            "auth code secret must have at least 32 bytes, got 31"
        );
        assert!(AuthConfig::new(vec![7; 32], false).is_ok());
    }
}
