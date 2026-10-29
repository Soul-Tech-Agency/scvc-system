use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use zeroize::Zeroizing;

mod credential;

pub use credential::CredentialSecretStore;

pub const SERVICE: &str = "SCVC Balança";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SecretKey {
    ApiKey,
    SqlPassword,
}

impl SecretKey {
    pub fn account(self) -> &'static str {
        match self {
            SecretKey::ApiKey => "api-key",
            SecretKey::SqlPassword => "sql",
        }
    }
}

pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Secret(Zeroizing::new(value.into()))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl Clone for Secret {
    fn clone(&self) -> Self {
        Secret::new(self.expose())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    #[error("credential store unavailable: {0}")]
    Unavailable(String),
    #[error("secret value rejected: {0}")]
    Invalid(&'static str),
}

pub trait SecretStore: Send + Sync {
    fn get(&self, key: SecretKey) -> Result<Option<Secret>, SecretError>;
    fn set(&self, key: SecretKey, value: &Secret) -> Result<(), SecretError>;
    fn delete(&self, key: SecretKey) -> Result<(), SecretError>;

    fn has(&self, key: SecretKey) -> Result<bool, SecretError> {
        Ok(self.get(key)?.is_some())
    }
}

pub fn validate(key: SecretKey, value: &Secret) -> Result<(), SecretError> {
    let v = value.expose();
    if v.trim().is_empty() {
        return Err(SecretError::Invalid("empty"));
    }
    if v.chars().any(char::is_control) {
        return Err(SecretError::Invalid("control character"));
    }
    if v.len() > 1024 {
        return Err(SecretError::Invalid("too long"));
    }
    if key == SecretKey::ApiKey {
        let mut parts = v.splitn(2, '.');
        let id = parts.next().unwrap_or_default();
        let secret = parts.next().unwrap_or_default();
        if id.is_empty() || secret.is_empty() || v.contains(char::is_whitespace) {
            return Err(SecretError::Invalid(
                "integration key must be <id>.<secret>",
            ));
        }
    }
    Ok(())
}

#[derive(Default)]
pub struct MemorySecretStore {
    values: Mutex<HashMap<SecretKey, Secret>>,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for MemorySecretStore {
    fn get(&self, key: SecretKey) -> Result<Option<Secret>, SecretError> {
        let values = self
            .values
            .lock()
            .map_err(|_| SecretError::Unavailable("poisoned".into()))?;
        Ok(values.get(&key).cloned())
    }

    fn set(&self, key: SecretKey, value: &Secret) -> Result<(), SecretError> {
        validate(key, value)?;
        let mut values = self
            .values
            .lock()
            .map_err(|_| SecretError::Unavailable("poisoned".into()))?;
        values.insert(key, value.clone());
        Ok(())
    }

    fn delete(&self, key: SecretKey) -> Result<(), SecretError> {
        let mut values = self
            .values
            .lock()
            .map_err(|_| SecretError::Unavailable("poisoned".into()))?;
        values.remove(&key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_never_shows_the_value() {
        let s = Secret::new("abc.supersecret");
        assert_eq!(format!("{s:?}"), "Secret(***)");
    }

    #[test]
    fn memory_store_round_trip_and_delete() {
        let store = MemorySecretStore::new();
        assert!(!store.has(SecretKey::ApiKey).unwrap());
        store
            .set(SecretKey::ApiKey, &Secret::new("k1.s3cret"))
            .unwrap();
        assert_eq!(
            store.get(SecretKey::ApiKey).unwrap().unwrap().expose(),
            "k1.s3cret"
        );
        store.delete(SecretKey::ApiKey).unwrap();
        assert!(store.get(SecretKey::ApiKey).unwrap().is_none());
    }

    #[test]
    fn rejects_malformed_values() {
        let store = MemorySecretStore::new();
        assert!(store.set(SecretKey::ApiKey, &Secret::new("nodot")).is_err());
        assert!(store.set(SecretKey::ApiKey, &Secret::new("a.b c")).is_err());
        assert!(
            store
                .set(SecretKey::SqlPassword, &Secret::new("  "))
                .is_err()
        );
        assert!(
            store
                .set(SecretKey::SqlPassword, &Secret::new("p\nw"))
                .is_err()
        );
        assert!(
            store
                .set(SecretKey::SqlPassword, &Secret::new("p w"))
                .is_ok()
        );
    }
}

pub const STORE_UNAVAILABLE: &str = "credential manager unavailable";

#[derive(Debug, Default, Clone, Copy)]
pub struct UnavailableSecretStore;

impl SecretStore for UnavailableSecretStore {
    fn get(&self, _key: SecretKey) -> Result<Option<Secret>, SecretError> {
        Err(SecretError::Unavailable(STORE_UNAVAILABLE.into()))
    }

    fn set(&self, _key: SecretKey, _value: &Secret) -> Result<(), SecretError> {
        Err(SecretError::Unavailable(STORE_UNAVAILABLE.into()))
    }

    fn delete(&self, _key: SecretKey) -> Result<(), SecretError> {
        Err(SecretError::Unavailable(STORE_UNAVAILABLE.into()))
    }
}
