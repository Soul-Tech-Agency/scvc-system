use std::collections::BTreeSet;

use shared_kernel::RepositoryError;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::application::secrets::{hash_secret, is_secret_format, same};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticatedKey {
    pub key_id: Uuid,
    pub company_id: Uuid,
    pub permissions: BTreeSet<String>,
}

#[derive(FromRow)]
struct KeyRow {
    company_id: Uuid,
    secret_hash: String,
    permissions: Vec<String>,
}

pub async fn authenticate_key(
    pool: &PgPool,
    key: &str,
) -> Result<Option<AuthenticatedKey>, RepositoryError> {
    let Some((id, secret)) = key.split_once('.') else {
        return Ok(None);
    };
    let Ok(key_id) = Uuid::parse_str(id) else {
        return Ok(None);
    };
    if !is_secret_format(secret) {
        return Ok(None);
    }
    let row = sqlx::query_as::<_, KeyRow>(
        "SELECT company_id, secret_hash, permissions FROM auth.integration_keys \
         WHERE id = $1 AND revoked_at IS NULL",
    )
    .bind(key_id)
    .fetch_optional(pool)
    .await?;

    Ok(row
        .filter(|row| same(&row.secret_hash, &hash_secret(secret)))
        .map(|row| AuthenticatedKey {
            key_id,
            company_id: row.company_id,
            permissions: row.permissions.into_iter().collect(),
        }))
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::Caller;
    use shared_kernel::events::ActionPerformed;
    use shared_kernel::value_objects::Permission;

    use super::*;
    use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
    use crate::application::secrets::generate_secret;
    use crate::enterprise::entities::integration_key::IntegrationKey;
    use crate::infra::database::integration_key_repository::PgIntegrationKeyRepository;
    use crate::infra::database::test_support::create_outbox;

    const CATALOG: &[&str] = &["ticket:create", "partner:read"];

    async fn create(pool: &PgPool) -> (String, IntegrationKey) {
        let secret = generate_secret().unwrap();
        let key = IntegrationKey::new(
            Uuid::now_v7(),
            "Balança",
            hash_secret(&secret),
            secret[secret.len() - 4..].to_string(),
            CATALOG
                .iter()
                .map(|value| Permission::new(value, CATALOG).unwrap())
                .collect(),
            Uuid::now_v7(),
            Utc::now(),
        )
        .unwrap();
        PgIntegrationKeyRepository::new(pool.clone())
            .register(
                &key,
                &ActionPerformed::new(
                    &Caller::system(None),
                    "auth.test",
                    "integration_key",
                    key.id(),
                ),
            )
            .await
            .unwrap();
        (format!("{}.{}", key.id(), secret), key)
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn authenticates_an_active_key(pool: PgPool) {
        create_outbox(&pool).await;
        let (full, key) = create(&pool).await;

        assert_eq!(
            authenticate_key(&pool, &full).await.unwrap(),
            Some(AuthenticatedKey {
                key_id: key.id(),
                company_id: key.company_id(),
                permissions: CATALOG.iter().map(|value| value.to_string()).collect(),
            })
        );
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn rejects_a_wrong_secret(pool: PgPool) {
        create_outbox(&pool).await;
        let (_, key) = create(&pool).await;

        let wrong = format!("{}.{}", key.id(), generate_secret().unwrap());

        assert_eq!(authenticate_key(&pool, &wrong).await.unwrap(), None);
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn rejects_a_revoked_key(pool: PgPool) {
        create_outbox(&pool).await;
        let (full, mut key) = create(&pool).await;

        key.revoke(Utc::now());
        PgIntegrationKeyRepository::new(pool.clone())
            .revoke(
                &key,
                &ActionPerformed::new(
                    &Caller::system(None),
                    "auth.test",
                    "integration_key",
                    key.id(),
                ),
            )
            .await
            .unwrap();

        assert_eq!(authenticate_key(&pool, &full).await.unwrap(), None);
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn a_malformed_key_is_none(pool: PgPool) {
        for key in [
            "",
            "abc",
            "not-a-uuid.secret",
            &format!("{}.", Uuid::now_v7()),
            &Uuid::now_v7().to_string(),
        ] {
            assert_eq!(authenticate_key(&pool, key).await.unwrap(), None);
        }
    }
}
