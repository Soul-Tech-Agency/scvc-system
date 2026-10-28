use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::queries::assistant::AssistantTokenIdentity;
use crate::application::queries::integration_key::{IntegrationKeySummary, KeyIdentity};
use crate::application::queries::session::SessionIdentity;
use crate::enterprise::entities::assistant_connection::TokenKind;
use crate::enterprise::entities::integration_key::IntegrationKey;
use crate::enterprise::value_objects::assistant_scope::AssistantScope;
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

#[derive(sqlx::FromRow)]
struct AssistantTokenRow {
    id: Uuid,
    user_id: Uuid,
    company_id: Uuid,
    client_id: String,
    scope: String,
    resource: String,
    expires_at: DateTime<Utc>,
    token_hash: String,
}

pub async fn authenticate_assistant_token(
    pool: &PgPool,
    token: &str,
) -> Result<Option<AssistantTokenIdentity>, RepositoryError> {
    if !token.starts_with(TokenKind::Access.prefix()) {
        return Ok(None);
    }
    let hash = SecretHash::of(token);
    let row: Option<AssistantTokenRow> = sqlx::query_as(
        "WITH found AS (
               SELECT c.id, c.user_id, c.company_id, c.client_id, c.scope, c.resource,
                      t.expires_at, t.token_hash
               FROM auth.assistant_tokens t
               JOIN auth.assistant_connections c ON c.id = t.connection_id
               WHERE t.token_hash = $1 AND t.kind = 'access' AND t.spent_at IS NULL
                 AND t.expires_at > now() AND c.revoked_at IS NULL
             ), touched AS (
               UPDATE auth.assistant_connections SET last_used_at = now()
               WHERE id IN (SELECT id FROM found)
                 AND (last_used_at IS NULL OR last_used_at < now() - interval '1 minute')
             )
             SELECT id, user_id, company_id, client_id, scope, resource, expires_at, token_hash
             FROM found",
    )
    .bind(hash.as_str())
    .fetch_optional(pool)
    .await?;
    let Some(row) = row.filter(|row| same(&row.token_hash, hash.as_str())) else {
        return Ok(None);
    };
    let scope = AssistantScope::parse(&row.scope).map_err(corrupt)?;
    Ok(Some(AssistantTokenIdentity {
        connection_id: row.id,
        user_id: row.user_id,
        company_id: row.company_id,
        client_id: row.client_id,
        scope: scope.as_str().to_string(),
        permissions: scope
            .permissions()
            .iter()
            .map(|value| value.to_string())
            .collect(),
        resource: row.resource,
        expires_at: row.expires_at,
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

    async fn assistant_connection(pool: &PgPool, revoked: bool) -> (Uuid, String, String) {
        use crate::application::repositories::traits::assistant_repository::AssistantRepository;
        use crate::application::usecases::fixtures::{allowed_authorization, connection, token};
        use crate::enterprise::entities::assistant_connection::TokenKind;
        use crate::infra::database::assistant_repository::PgAssistantRepository;

        let repository = PgAssistantRepository::new(pool.clone());
        let action = ActionPerformed::new(
            &Caller::system(None),
            "auth.assistant.test",
            "assistant_connection",
            Uuid::now_v7(),
        );
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut authorization =
            allowed_authorization(user_id, company_id, &Uuid::now_v7().to_string());
        repository
            .register_authorization(&authorization, &action)
            .await
            .unwrap();
        repository
            .decide_authorization(&authorization, &action)
            .await
            .unwrap();
        let connection = connection(user_id, company_id);
        authorization.redeem(connection.id, Utc::now()).unwrap();
        let (access, access_token) = token(&connection, TokenKind::Access);
        let (refresh, refresh_token) = token(&connection, TokenKind::Refresh);
        repository
            .redeem_code(
                &authorization,
                &connection,
                &[access_token, refresh_token],
                &action,
            )
            .await
            .unwrap();
        if revoked {
            repository
                .revoke_connection(connection.id, Utc::now(), &action)
                .await
                .unwrap();
        }
        (connection.id, access, refresh)
    }

    async fn last_used(pool: &PgPool, id: Uuid) -> Option<chrono::DateTime<Utc>> {
        sqlx::query_scalar("SELECT last_used_at FROM auth.assistant_connections WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn an_access_token_authenticates_its_member_company_and_scope(pool: PgPool) {
        migrate(&pool).await;
        let (connection_id, access, _) = assistant_connection(&pool, false).await;

        let identity = authenticate_assistant_token(&pool, &access)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(identity.connection_id, connection_id);
        assert_eq!(identity.scope, "read");
        assert_eq!(identity.resource, "https://mcp.example.com/mcp");
        assert!(identity.permissions.contains("partner:read"));
        assert!(!identity.permissions.contains("employee:read"));
    }

    #[sqlx::test(migrations = false)]
    async fn a_full_connection_is_stored_and_carries_no_fixed_permission(pool: PgPool) {
        migrate(&pool).await;
        let (connection_id, access, _) = assistant_connection(&pool, false).await;
        sqlx::query("UPDATE auth.assistant_connections SET scope = 'full' WHERE id = $1")
            .bind(connection_id)
            .execute(&pool)
            .await
            .unwrap();
        let narrowed =
            sqlx::query("UPDATE auth.assistant_connections SET scope = 'write' WHERE id = $1")
                .bind(connection_id)
                .execute(&pool)
                .await;

        let identity = authenticate_assistant_token(&pool, &access)
            .await
            .unwrap()
            .unwrap();

        assert!(narrowed.is_err());
        assert_eq!(identity.scope, "full");
        assert!(identity.permissions.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn stored_read_and_partners_titles_connections_keep_their_permissions_and_the_widening_is_reversible(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (read_id, read_access, _) = assistant_connection(&pool, false).await;
        let (partners_id, partners_access, _) = assistant_connection(&pool, false).await;
        sqlx::query(
            "UPDATE auth.assistant_connections SET scope = 'partners_titles' WHERE id = $1",
        )
        .bind(partners_id)
        .execute(&pool)
        .await
        .unwrap();
        let down = include_str!(
            "../../../migrations/20261028120000_widen_assistant_scope_to_full.down.sql"
        );
        let up =
            include_str!("../../../migrations/20261028120000_widen_assistant_scope_to_full.up.sql");

        sqlx::raw_sql(sqlx::AssertSqlSafe(down.to_string()))
            .execute(&pool)
            .await
            .unwrap();
        sqlx::raw_sql(sqlx::AssertSqlSafe(up.to_string()))
            .execute(&pool)
            .await
            .unwrap();
        let read = authenticate_assistant_token(&pool, &read_access)
            .await
            .unwrap()
            .unwrap();
        let partners = authenticate_assistant_token(&pool, &partners_access)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(read.connection_id, read_id);
        assert_eq!(read.scope, "read");
        assert!(!read.permissions.is_empty());
        assert!(read.permissions.iter().all(|p| p.ends_with(":read")));
        assert_eq!(partners.scope, "partners_titles");
        for permission in [
            "partner:create",
            "partner:update",
            "title:create",
            "title:update",
        ] {
            assert!(
                partners.permissions.iter().any(|p| p == permission),
                "{permission}"
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_last_use_is_written_at_most_once_a_minute(pool: PgPool) {
        migrate(&pool).await;
        let (connection_id, access, _) = assistant_connection(&pool, false).await;

        authenticate_assistant_token(&pool, &access).await.unwrap();
        let first = last_used(&pool, connection_id).await.unwrap();
        authenticate_assistant_token(&pool, &access).await.unwrap();
        assert_eq!(last_used(&pool, connection_id).await, Some(first));

        sqlx::query(
            "UPDATE auth.assistant_connections SET last_used_at = now() - interval '2 minutes'
             WHERE id = $1",
        )
        .bind(connection_id)
        .execute(&pool)
        .await
        .unwrap();
        authenticate_assistant_token(&pool, &access).await.unwrap();
        assert!(last_used(&pool, connection_id).await.unwrap() > first);
    }

    #[sqlx::test(migrations = false)]
    async fn a_refresh_token_a_revoked_connection_or_another_text_does_not_authenticate(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (_, _, refresh) = assistant_connection(&pool, false).await;
        let (revoked_id, revoked, _) = assistant_connection(&pool, true).await;

        for token in [
            refresh.as_str(),
            revoked.as_str(),
            "sca_unknown",
            "",
            &revoked[4..],
        ] {
            assert_eq!(
                authenticate_assistant_token(&pool, token).await.unwrap(),
                None,
                "{token}"
            );
        }
        assert_eq!(last_used(&pool, revoked_id).await, None);
    }
}
