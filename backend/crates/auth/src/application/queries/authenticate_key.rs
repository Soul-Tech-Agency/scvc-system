use std::collections::BTreeSet;

use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticatedKey {
    pub key_id: Uuid,
    pub company_id: Uuid,
    pub permissions: BTreeSet<String>,
}

pub async fn authenticate_key(
    pool: &PgPool,
    key: &str,
) -> Result<Option<AuthenticatedKey>, RepositoryError> {
    let _ = (pool, key);
    todo!()
}
