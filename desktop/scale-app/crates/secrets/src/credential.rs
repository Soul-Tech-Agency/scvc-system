use std::collections::HashMap;
use std::sync::Arc;

use keyring_core::{CredentialStore, Entry, Error};

use crate::{SERVICE, Secret, SecretError, SecretKey, SecretStore, validate};

pub struct CredentialSecretStore {
    store: Arc<CredentialStore>,
    persistence: Option<&'static str>,
}

fn unavailable(error: Error) -> SecretError {
    let kind = match error {
        Error::NoStorageAccess(_) => "no access to the credential store",
        Error::PlatformFailure(_) => "credential store failure",
        Error::BadEncoding(_) | Error::BadDataFormat(..) => "stored secret unreadable",
        Error::TooLong(..) => "secret too long for the credential store",
        _ => "credential store error",
    };
    SecretError::Unavailable(kind.into())
}

impl CredentialSecretStore {
    pub fn new(store: Arc<CredentialStore>) -> Self {
        CredentialSecretStore {
            store,
            persistence: None,
        }
    }

    #[cfg(windows)]
    pub fn windows() -> Result<Self, SecretError> {
        let store = windows_native_keyring_store::Store::new().map_err(unavailable)?;
        Ok(CredentialSecretStore {
            store,
            persistence: Some("Local"),
        })
    }

    fn entry(&self, key: SecretKey) -> Result<Entry, SecretError> {
        let modifiers = self
            .persistence
            .map(|p| HashMap::from([("persistence", p)]));
        self.store
            .build(SERVICE, key.account(), modifiers.as_ref())
            .map_err(unavailable)
    }
}

impl SecretStore for CredentialSecretStore {
    fn get(&self, key: SecretKey) -> Result<Option<Secret>, SecretError> {
        match self.entry(key)?.get_password() {
            Ok(value) => Ok(Some(Secret::new(value))),
            Err(Error::NoEntry) => Ok(None),
            Err(e) => Err(unavailable(e)),
        }
    }

    fn set(&self, key: SecretKey, value: &Secret) -> Result<(), SecretError> {
        validate(key, value)?;
        self.entry(key)?
            .set_password(value.expose())
            .map_err(unavailable)
    }

    fn delete(&self, key: SecretKey) -> Result<(), SecretError> {
        match self.entry(key)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(e) => Err(unavailable(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> CredentialSecretStore {
        CredentialSecretStore::new(keyring_core::mock::Store::new().unwrap())
    }

    #[test]
    fn round_trip_through_a_credential_store() {
        let s = store();
        assert!(s.get(SecretKey::ApiKey).unwrap().is_none());
        s.set(SecretKey::ApiKey, &Secret::new("k1.abc")).unwrap();
        s.set(SecretKey::SqlPassword, &Secret::new("p@ss")).unwrap();
        assert_eq!(
            s.get(SecretKey::ApiKey).unwrap().unwrap().expose(),
            "k1.abc"
        );
        assert_eq!(
            s.get(SecretKey::SqlPassword).unwrap().unwrap().expose(),
            "p@ss"
        );
        s.set(SecretKey::ApiKey, &Secret::new("k2.def")).unwrap();
        assert_eq!(
            s.get(SecretKey::ApiKey).unwrap().unwrap().expose(),
            "k2.def"
        );
        s.delete(SecretKey::ApiKey).unwrap();
        s.delete(SecretKey::ApiKey).unwrap();
        assert!(s.get(SecretKey::ApiKey).unwrap().is_none());
    }

    #[test]
    fn invalid_values_never_reach_the_store() {
        let s = store();
        assert!(s.set(SecretKey::ApiKey, &Secret::new("no-dot")).is_err());
        assert!(s.get(SecretKey::ApiKey).unwrap().is_none());
    }

    #[test]
    fn errors_carry_no_secret() {
        let e = unavailable(Error::BadEncoding(b"k1.secretvalue".to_vec()));
        assert!(!format!("{e} {e:?}").contains("secretvalue"));
    }
}
