use scale_core::store::Store;

pub const PENDING_COUNT: &str = "--pending-count";
pub const FORGET_CREDENTIALS: &str = "--forget-credentials";
const MAX_CODE: u64 = 9_999;
const UNKNOWN: i32 = -1;

pub fn run(mut args: impl Iterator<Item = String>) -> Option<i32> {
    match args.next().as_deref() {
        Some(PENDING_COUNT) => Some(pending_count()),
        Some(FORGET_CREDENTIALS) => Some(forget_credentials()),
        _ => None,
    }
}

fn pending_count() -> i32 {
    let Some(paths) = scale_shell::paths::AppPaths::from_env() else {
        return UNKNOWN;
    };
    if !paths.database.exists() {
        return 0;
    }
    Store::open_reader(&paths.database)
        .and_then(|store| store.open_work())
        .map(|n| n.min(MAX_CODE) as i32)
        .unwrap_or(UNKNOWN)
}

fn forget_credentials() -> i32 {
    #[cfg(windows)]
    {
        use scale_secrets::{SecretKey, SecretStore};
        if let Ok(store) = scale_secrets::CredentialSecretStore::windows() {
            for key in [SecretKey::ApiKey, SecretKey::SqlPassword] {
                let _ = store.delete(key);
            }
        }
    }
    0
}
