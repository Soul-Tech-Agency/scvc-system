use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::queries::integration_key::{IntegrationKeySummary, KeyIdentity};
use crate::application::queries::session::SessionIdentity;
use crate::enterprise::entities::integration_key::IntegrationKey;
use crate::enterprise::value_objects::secret::{SecretHash, same};

pub async fn authenticate_session(
    pool: &PgPool,
    token: &str,
) -> Result<Option<SessionIdentity>, RepositoryError> {
    let hash = SecretHash::of(token);
    let row: Option<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT id, user_id, token_hash FROM auth.sessions
         WHERE token_hash = $1 AND ended_at IS NULL AND expires_at > now()",
    )
    .bind(hash.as_str())
    .fetch_optional(pool)
    .await?;

    Ok(row
        .filter(|(_, _, stored)| same(stored, hash.as_str()))
        .map(|(session_id, user_id, _)| SessionIdentity {
            session_id,
            user_id,
        }))
}

pub async fn authenticate_key(
    pool: &PgPool,
    key: &str,
) -> Result<Option<KeyIdentity>, RepositoryError> {
    let Some((key_id, secret)) = IntegrationKey::parse(key) else {
        return Ok(None);
    };
    let row: Option<(Uuid, String, Vec<String>)> = sqlx::query_as(
        "SELECT company_id, secret_hash, permissions FROM auth.integration_keys
         WHERE id = $1 AND revoked_at IS NULL",
    )
    .bind(key_id)
    .fetch_optional(pool)
    .await?;
    let Some((company_id, secret_hash, permissions)) = row else {
        return Ok(None);
    };

    let secret_hash = SecretHash::restore(&secret_hash).map_err(corrupt)?;
    Ok(secret_hash.matches(secret).then(|| KeyIdentity {
        key_id,
        company_id,
        permissions: permissions.into_iter().collect(),
    }))
}

pub async fn find_integration_keys(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<IntegrationKeySummary>, RepositoryError> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, name FROM auth.integration_keys
         WHERE company_id = $1 AND id = ANY($2)",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|(id, name)| IntegrationKeySummary { id, name })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::convert::Infallible;

    use chrono::{TimeDelta, Utc};
    use shared_kernel::Caller;
    use shared_kernel::events::ActionPerformed;
    use shared_kernel::value_objects::Permission;

    use super::*;
    use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
    use crate::enterprise::value_objects::secret::Secret;
    use crate::infra::database::integration_key_repository::PgIntegrationKeyRepository;
    use crate::infra::database::testing::migrate;

    fn secret(byte: u8) -> Secret {
        Secret::generate(|bytes| {
            bytes.fill(byte);
            Ok::<_, Infallible>(())
        })
        .unwrap()
    }

    async fn insert_session(
        pool: &PgPool,
        token: &Secret,
        expires_in: TimeDelta,
        ended: bool,
    ) -> Uuid {
        let id = Uuid::now_v7();
        let now = Utc::now();
        sqlx::query(
            "INSERT INTO auth.sessions (id, user_id, token_hash, created_at, expires_at, ended_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(Uuid::now_v7())
        .bind(token.hash().as_str())
        .bind(now - TimeDelta::days(1))
        .bind(now + expires_in)
        .bind(ended.then_some(now))
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test(migrations = false)]
    async fn an_active_session_authenticates_by_its_token(pool: PgPool) {
        migrate(&pool).await;
        let token = secret(1);
        let id = insert_session(&pool, &token, TimeDelta::days(1), false).await;

        let identity = authenticate_session(&pool, token.as_str())
            .await
            .unwrap()
            .unwrap();

        assert_eq!(identity.session_id, id);
    }

    #[sqlx::test(migrations = false)]
    async fn an_ended_an_expired_or_an_unknown_session_does_not_authenticate(pool: PgPool) {
        migrate(&pool).await;
        let (ended, expired) = (secret(1), secret(2));
        insert_session(&pool, &ended, TimeDelta::days(1), true).await;
        insert_session(&pool, &expired, -TimeDelta::seconds(1), false).await;

        for token in [ended.as_str(), expired.as_str(), secret(3).as_str(), ""] {
            assert_eq!(authenticate_session(&pool, token).await.unwrap(), None);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_key_authenticates_with_its_company_and_permissions_until_revoked(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let secret = secret(5);
        let permissions: BTreeSet<Permission> = ["ticket:create", "ticket:read"]
            .iter()
            .map(|value| Permission::new(value, &["ticket:create", "ticket:read"]).unwrap())
            .collect();
        let mut key =
            IntegrationKey::new(company_id, "Balança", permissions, Uuid::now_v7(), &secret)
                .unwrap();
        let action = ActionPerformed::new(
            &Caller::system(None),
            "auth.integration_key.test",
            "integration_key",
            key.id(),
        );
        repository.register(&key, &action).await.unwrap();

        let identity = authenticate_key(&pool, &key.key(&secret))
            .await
            .unwrap()
            .unwrap();

        assert_eq!(identity.key_id, key.id());
        assert_eq!(identity.company_id, company_id);
        assert_eq!(
            identity.permissions,
            BTreeSet::from(["ticket:create".to_string(), "ticket:read".to_string()])
        );
        key.revoke(Utc::now());
        repository.save(&key, &action).await.unwrap();
        assert_eq!(
            authenticate_key(&pool, &key.key(&secret)).await.unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_wrong_secret_or_a_malformed_key_does_not_authenticate(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool.clone());
        let secret = secret(5);
        let key = IntegrationKey::new(
            Uuid::now_v7(),
            "Balança",
            [Permission::new("ticket:read", &["ticket:read"]).unwrap()].into(),
            Uuid::now_v7(),
            &secret,
        )
        .unwrap();
        repository
            .register(
                &key,
                &ActionPerformed::new(
                    &Caller::system(None),
                    "auth.integration_key.test",
                    "integration_key",
                    key.id(),
                ),
            )
            .await
            .unwrap();

        for attempt in [
            format!("{}.{}", key.id(), self::secret(6).as_str()),
            format!("{}.", key.id()),
            format!("{}.{}", Uuid::now_v7(), secret.as_str()),
            secret.as_str().to_string(),
            String::new(),
        ] {
            assert_eq!(
                authenticate_key(&pool, &attempt).await.unwrap(),
                None,
                "{attempt}"
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn finds_the_names_of_the_company_keys_revoked_ones_included(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let permissions: BTreeSet<Permission> =
            [Permission::new("ticket:read", &["ticket:read"]).unwrap()].into();
        let key = |company_id: Uuid, name: &str| {
            IntegrationKey::new(
                company_id,
                name,
                permissions.clone(),
                Uuid::now_v7(),
                &secret(5),
            )
            .unwrap()
        };
        let scale = key(company_id, "Balança");
        let mut revoked = key(company_id, "Antiga");
        let elsewhere = key(Uuid::now_v7(), "De outra companhia");
        let action = ActionPerformed::new(
            &Caller::system(None),
            "auth.integration_key.test",
            "integration_key",
            Uuid::now_v7(),
        );
        for key in [&scale, &revoked, &elsewhere] {
            repository.register(key, &action).await.unwrap();
        }
        revoked.revoke(Utc::now());
        repository.save(&revoked, &action).await.unwrap();

        let mut found = find_integration_keys(
            &pool,
            company_id,
            &[scale.id(), revoked.id(), elsewhere.id(), Uuid::now_v7()],
        )
        .await
        .unwrap();
        found.sort_by(|a, b| a.name.cmp(&b.name));

        assert_eq!(
            found,
            [
                IntegrationKeySummary {
                    id: revoked.id(),
                    name: "Antiga".to_string()
                },
                IntegrationKeySummary {
                    id: scale.id(),
                    name: "Balança".to_string()
                },
            ]
        );
    }
}
