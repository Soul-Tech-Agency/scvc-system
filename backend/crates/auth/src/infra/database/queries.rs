use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::queries::assistant::{AssistantTokenCompany, AssistantTokenIdentity};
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
    client_id: String,
    resource: String,
    expires_at: DateTime<Utc>,
    token_hash: String,
    row_id: Uuid,
    company_id: Uuid,
    scope: String,
    ever_multi_company: bool,
}

pub async fn authenticate_assistant_token(
    pool: &PgPool,
    token: &str,
) -> Result<Option<AssistantTokenIdentity>, RepositoryError> {
    if !token.starts_with(TokenKind::Access.prefix()) {
        return Ok(None);
    }
    let hash = SecretHash::of(token);
    let rows: Vec<AssistantTokenRow> = sqlx::query_as(
        "WITH found AS (
               SELECT c.id, c.user_id, c.client_id, c.resource, c.ever_multi_company, t.expires_at,
                      t.token_hash
               FROM auth.assistant_tokens t
               JOIN auth.assistant_connections c ON c.id = t.connection_id
               WHERE t.token_hash = $1 AND t.kind = 'access' AND t.spent_at IS NULL
                 AND t.expires_at > now() AND c.revoked_at IS NULL
             ), touched AS (
               UPDATE auth.assistant_connections SET last_used_at = now()
               WHERE id IN (SELECT id FROM found)
                 AND (last_used_at IS NULL OR last_used_at < now() - interval '1 minute')
             )
             SELECT f.id, f.user_id, f.client_id, f.resource, f.expires_at, f.token_hash,
                    f.ever_multi_company, r.id AS row_id, r.company_id, r.scope
             FROM found f
             JOIN auth.assistant_connection_companies r
               ON r.connection_id = f.id AND r.removed_at IS NULL
             ORDER BY r.added_at, r.id",
    )
    .bind(hash.as_str())
    .fetch_all(pool)
    .await?;
    let Some(first) = rows.first() else {
        return Ok(None);
    };
    if !same(&first.token_hash, hash.as_str()) {
        return Ok(None);
    }
    let companies = rows
        .iter()
        .map(|row| {
            let scope = AssistantScope::parse(&row.scope).map_err(corrupt)?;
            Ok(AssistantTokenCompany {
                row_id: row.row_id,
                company_id: row.company_id,
                scope: scope.as_str().to_string(),
                permissions: scope
                    .permissions()
                    .iter()
                    .map(|value| value.to_string())
                    .collect(),
            })
        })
        .collect::<Result<_, RepositoryError>>()?;
    Ok(Some(AssistantTokenIdentity {
        connection_id: first.id,
        user_id: first.user_id,
        client_id: first.client_id.clone(),
        resource: first.resource.clone(),
        expires_at: first.expires_at,
        ever_multi_company: first.ever_multi_company,
        companies,
    }))
}

pub async fn record_assistant_company_use(
    pool: &PgPool,
    row_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "UPDATE auth.assistant_connection_companies SET last_used_at = now()
         WHERE id = $1 AND removed_at IS NULL
           AND (last_used_at IS NULL OR last_used_at < now() - interval '1 minute')",
    )
    .bind(row_id)
    .execute(pool)
    .await?;
    Ok(())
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

/// ADR 0018 G-4: whether a key of the company is still in use (not revoked) and holds at least
/// one of `permissions`. An unknown key, or one of another company, is `false`.
pub async fn is_integration_key_active(
    pool: &PgPool,
    company_id: Uuid,
    key_id: Uuid,
    permissions: &[&str],
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM auth.integration_keys
             WHERE company_id = $1 AND id = $2 AND revoked_at IS NULL
               AND permissions && $3::text[])",
    )
    .bind(company_id)
    .bind(key_id)
    .bind(permissions)
    .fetch_one(pool)
    .await?)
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
    use crate::enterprise::entities::assistant_connection::{AssistantConnection, RevokeReason};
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

    async fn assistant_connection_in(
        pool: &PgPool,
        companies: &[(Uuid, AssistantScope)],
    ) -> (AssistantConnection, String, String) {
        use crate::application::repositories::traits::assistant_repository::AssistantRepository;
        use crate::application::usecases::fixtures::{authorization_params, connection_in, token};
        use crate::enterprise::entities::assistant_authorization::{
            AssistantAuthorization, AuthorizationParams, GrantCompany,
        };
        use crate::infra::database::assistant_repository::PgAssistantRepository;

        let repository = PgAssistantRepository::new(pool.clone());
        let action = ActionPerformed::new(
            &Caller::system(None),
            "auth.assistant.test",
            "assistant_connection",
            Uuid::now_v7(),
        );
        let user_id = Uuid::now_v7();
        let mut authorization = AssistantAuthorization::new(
            AuthorizationParams {
                scopes: vec![AssistantScope::Read, AssistantScope::Full],
                ..authorization_params()
            },
            Utc::now(),
        )
        .unwrap();
        repository
            .register_authorization(&authorization, &action)
            .await
            .unwrap();
        authorization
            .allow(
                user_id,
                companies
                    .iter()
                    .map(|(company_id, scope)| GrantCompany {
                        company_id: *company_id,
                        scope: *scope,
                    })
                    .collect(),
                SecretHash::of(&Uuid::now_v7().to_string()),
                Utc::now(),
            )
            .unwrap();
        repository
            .decide_authorization(&authorization, std::slice::from_ref(&action))
            .await
            .unwrap();
        let connection = connection_in(user_id, companies);
        authorization.redeem(connection.id, Utc::now()).unwrap();
        let (access, access_token) = token(&connection, TokenKind::Access);
        let (refresh, refresh_token) = token(&connection, TokenKind::Refresh);
        repository
            .redeem_code(
                &authorization,
                &connection,
                &[access_token, refresh_token],
                &[],
                &[action],
            )
            .await
            .unwrap();
        (connection, access, refresh)
    }

    async fn assistant_connection(pool: &PgPool, revoked: bool) -> (Uuid, String, String) {
        use crate::application::repositories::traits::assistant_repository::AssistantRepository;
        use crate::infra::database::assistant_repository::PgAssistantRepository;

        let (mut connection, access, refresh) =
            assistant_connection_in(pool, &[(Uuid::now_v7(), AssistantScope::Read)]).await;
        if revoked {
            connection.revoke(RevokeReason::Member, Utc::now());
            PgAssistantRepository::new(pool.clone())
                .revoke_connection(&connection, &[])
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

    async fn row_last_used(pool: &PgPool, id: Uuid) -> Option<chrono::DateTime<Utc>> {
        sqlx::query_scalar(
            "SELECT last_used_at FROM auth.assistant_connection_companies WHERE id = $1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn an_access_token_authenticates_its_member_and_its_one_company(pool: PgPool) {
        migrate(&pool).await;
        let (connection, access, _) =
            assistant_connection_in(&pool, &[(Uuid::now_v7(), AssistantScope::Read)]).await;

        let identity = authenticate_assistant_token(&pool, &access)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(identity.connection_id, connection.id);
        assert_eq!(identity.user_id, connection.user_id);
        assert_eq!(identity.resource, "https://mcp.example.com/mcp");
        assert!(!identity.ever_multi_company);
        assert_eq!(identity.companies.len(), 1);
        let company = &identity.companies[0];
        assert_eq!(company.row_id, connection.companies[0].id);
        assert_eq!(company.company_id, connection.companies[0].company_id);
        assert_eq!(company.scope, "read");
        assert!(company.permissions.contains("partner:read"));
        assert!(!company.permissions.contains("employee:read"));
    }

    #[sqlx::test(migrations = false)]
    async fn a_multi_company_token_carries_each_active_row_and_stays_ever_multi_after_a_purge(
        pool: PgPool,
    ) {
        use shared_kernel::events::InboxEntry;

        use crate::application::repositories::traits::assistant_repository::{
            AssistantRepository, ConnectionOwner, RowRemoval,
        };
        use crate::enterprise::entities::assistant_connection::CompanyRemovalReason;
        use crate::infra::database::assistant_repository::PgAssistantRepository;

        migrate(&pool).await;
        let (farm, merchant) = (Uuid::now_v7(), Uuid::now_v7());
        let (connection, access, _) = assistant_connection_in(
            &pool,
            &[
                (farm, AssistantScope::Full),
                (merchant, AssistantScope::Read),
            ],
        )
        .await;

        let identity = authenticate_assistant_token(&pool, &access)
            .await
            .unwrap()
            .unwrap();

        assert!(identity.ever_multi_company);
        let companies: Vec<(Uuid, &str, bool)> = identity
            .companies
            .iter()
            .map(|company| {
                (
                    company.company_id,
                    company.scope.as_str(),
                    company.permissions.is_empty(),
                )
            })
            .collect();
        assert_eq!(companies, [(farm, "full", true), (merchant, "read", false)]);

        let action = ActionPerformed::new(
            &Caller::system(None),
            "auth.assistant.test",
            "assistant_connection",
            connection.id,
        );
        PgAssistantRepository::new(pool.clone())
            .remove_company(
                &RowRemoval {
                    connection_id: connection.id,
                    row_id: connection.companies[1].id,
                    only_company: None,
                    reason: CompanyRemovalReason::MembershipLost,
                    removed_by: None,
                    removed_at: Utc::now(),
                },
                &action,
                &action,
            )
            .await
            .unwrap();
        let after = authenticate_assistant_token(&pool, &access)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(after.companies.len(), 1);
        assert_eq!(after.companies[0].company_id, farm);
        assert!(after.ever_multi_company);

        PgAssistantRepository::new(pool.clone())
            .purge_connections(
                ConnectionOwner::Company(merchant),
                &action,
                &InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "auth.assistant.CompanyPurged",
                },
            )
            .await
            .unwrap();
        let rows: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.assistant_connection_companies WHERE connection_id = $1",
        )
        .bind(connection.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(rows, 1);
        let purged = authenticate_assistant_token(&pool, &access)
            .await
            .unwrap()
            .unwrap();
        assert!(purged.ever_multi_company);
    }

    #[sqlx::test(migrations = false)]
    async fn a_connection_without_an_active_row_does_not_authenticate(pool: PgPool) {
        migrate(&pool).await;
        let (connection, access, _) =
            assistant_connection_in(&pool, &[(Uuid::now_v7(), AssistantScope::Read)]).await;
        sqlx::query(
            "UPDATE auth.assistant_connection_companies
             SET removed_at = now(), removed_reason = 'member' WHERE connection_id = $1",
        )
        .bind(connection.id)
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(
            authenticate_assistant_token(&pool, &access).await.unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_legacy_mirror_is_never_read_to_authenticate(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let (_, access, _) =
            assistant_connection_in(&pool, &[(company_id, AssistantScope::Read)]).await;
        let before = authenticate_assistant_token(&pool, &access)
            .await
            .unwrap()
            .unwrap();

        for mirror in [Some((Uuid::now_v7(), "full")), None] {
            sqlx::query("UPDATE auth.assistant_connections SET company_id = $1, scope = $2")
                .bind(mirror.map(|(id, _)| id))
                .bind(mirror.map(|(_, scope)| scope))
                .execute(&pool)
                .await
                .unwrap();
            let identity = authenticate_assistant_token(&pool, &access)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(identity.companies, before.companies);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_full_row_is_stored_and_carries_no_fixed_permission(pool: PgPool) {
        migrate(&pool).await;
        let (connection, access, _) =
            assistant_connection_in(&pool, &[(Uuid::now_v7(), AssistantScope::Read)]).await;
        sqlx::query("UPDATE auth.assistant_connection_companies SET scope = 'full' WHERE connection_id = $1")
            .bind(connection.id)
            .execute(&pool)
            .await
            .unwrap();
        let narrowed = sqlx::query(
            "UPDATE auth.assistant_connection_companies SET scope = 'write' WHERE connection_id = $1",
        )
        .bind(connection.id)
        .execute(&pool)
        .await;

        let identity = authenticate_assistant_token(&pool, &access)
            .await
            .unwrap()
            .unwrap();

        assert!(narrowed.is_err());
        assert_eq!(identity.companies[0].scope, "full");
        assert!(identity.companies[0].permissions.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_stored_partners_titles_row_keeps_its_permissions(pool: PgPool) {
        migrate(&pool).await;
        let (connection, access, _) =
            assistant_connection_in(&pool, &[(Uuid::now_v7(), AssistantScope::Read)]).await;
        sqlx::query(
            "UPDATE auth.assistant_connection_companies SET scope = 'partners_titles'
             WHERE connection_id = $1",
        )
        .bind(connection.id)
        .execute(&pool)
        .await
        .unwrap();

        let identity = authenticate_assistant_token(&pool, &access)
            .await
            .unwrap()
            .unwrap();

        let company = &identity.companies[0];
        assert_eq!(company.scope, "partners_titles");
        for permission in [
            "partner:create",
            "partner:update",
            "title:create",
            "title:update",
        ] {
            assert!(company.permissions.contains(permission), "{permission}");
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
    async fn a_rows_last_use_is_written_at_most_once_a_minute_and_never_on_a_removed_row(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (connection, _, _) = assistant_connection_in(
            &pool,
            &[
                (Uuid::now_v7(), AssistantScope::Read),
                (Uuid::now_v7(), AssistantScope::Read),
            ],
        )
        .await;
        let (row, removed) = (connection.companies[0].id, connection.companies[1].id);
        sqlx::query(
            "UPDATE auth.assistant_connection_companies
             SET removed_at = now(), removed_reason = 'member' WHERE id = $1",
        )
        .bind(removed)
        .execute(&pool)
        .await
        .unwrap();

        record_assistant_company_use(&pool, row).await.unwrap();
        let first = row_last_used(&pool, row).await.unwrap();
        record_assistant_company_use(&pool, row).await.unwrap();
        record_assistant_company_use(&pool, removed).await.unwrap();

        assert_eq!(row_last_used(&pool, row).await, Some(first));
        assert_eq!(row_last_used(&pool, removed).await, None);
        sqlx::query(
            "UPDATE auth.assistant_connection_companies
             SET last_used_at = now() - interval '2 minutes' WHERE id = $1",
        )
        .bind(row)
        .execute(&pool)
        .await
        .unwrap();
        record_assistant_company_use(&pool, row).await.unwrap();
        assert!(row_last_used(&pool, row).await.unwrap() > first);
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
