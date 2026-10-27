use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::traits::assistant_repository::{
    AssistantRepository, ConnectionOwner,
};
use crate::enterprise::entities::assistant_authorization::{
    AssistantAuthorization, AssistantAuthorizationRecord, AuthorizationParams, Decision, Grant,
};
use crate::enterprise::entities::assistant_connection::{
    AssistantConnection, AssistantToken, TokenKind,
};
use crate::enterprise::value_objects::assistant_scope::AssistantScope;
use crate::enterprise::value_objects::secret::SecretHash;

macro_rules! select_authorizations {
    () => {
        "SELECT a.id, a.client_id, a.client_name, a.redirect_uri, a.state, a.code_challenge,
                a.scopes, a.resource, a.created_at, a.expires_at, a.decided_by, a.decided_at,
                c.company_id, c.scope, c.code_hash, c.expires_at AS code_expires_at, c.used_at,
                c.connection_id
         FROM auth.assistant_authorizations a
         LEFT JOIN auth.assistant_codes c ON c.authorization_id = a.id"
    };
}

macro_rules! select_connections {
    () => {
        "SELECT id, user_id, company_id, client_id, client_name, scope, resource, created_at,
                last_used_at, last_refreshed_at, revoked_at
         FROM auth.assistant_connections"
    };
}

#[derive(sqlx::FromRow)]
struct AuthorizationRow {
    id: Uuid,
    client_id: String,
    client_name: String,
    redirect_uri: String,
    state: Option<String>,
    code_challenge: String,
    scopes: Vec<String>,
    resource: String,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    decided_by: Option<Uuid>,
    decided_at: Option<DateTime<Utc>>,
    company_id: Option<Uuid>,
    scope: Option<String>,
    code_hash: Option<String>,
    code_expires_at: Option<DateTime<Utc>>,
    used_at: Option<DateTime<Utc>>,
    connection_id: Option<Uuid>,
}

impl AuthorizationRow {
    fn into_authorization(self) -> Result<AssistantAuthorization, RepositoryError> {
        let grant = match (
            self.company_id,
            self.scope,
            self.code_hash,
            self.code_expires_at,
        ) {
            (Some(company_id), Some(scope), Some(code_hash), Some(expires_at)) => Some(Grant {
                company_id,
                scope: AssistantScope::parse(&scope).map_err(corrupt)?,
                code_hash: SecretHash::restore(&code_hash).map_err(corrupt)?,
                expires_at,
                used_at: self.used_at,
                connection_id: self.connection_id,
            }),
            _ => None,
        };
        let decision = match (self.decided_by, self.decided_at) {
            (Some(user_id), Some(decided_at)) => Some(Decision {
                user_id,
                decided_at,
                grant,
            }),
            _ => None,
        };
        AssistantAuthorization::restore(AssistantAuthorizationRecord {
            id: self.id,
            params: AuthorizationParams {
                client_id: self.client_id,
                client_name: self.client_name,
                redirect_uri: self.redirect_uri,
                state: self.state,
                code_challenge: self.code_challenge,
                scopes: self
                    .scopes
                    .iter()
                    .map(|scope| AssistantScope::parse(scope))
                    .collect::<Result<_, _>>()
                    .map_err(corrupt)?,
                resource: self.resource,
            },
            created_at: self.created_at,
            expires_at: self.expires_at,
            decision,
        })
        .map_err(corrupt)
    }
}

#[derive(sqlx::FromRow)]
struct ConnectionRow {
    id: Uuid,
    user_id: Uuid,
    company_id: Uuid,
    client_id: String,
    client_name: String,
    scope: String,
    resource: String,
    created_at: DateTime<Utc>,
    last_used_at: Option<DateTime<Utc>>,
    last_refreshed_at: Option<DateTime<Utc>>,
    revoked_at: Option<DateTime<Utc>>,
}

impl ConnectionRow {
    fn into_connection(self) -> Result<AssistantConnection, RepositoryError> {
        Ok(AssistantConnection {
            id: self.id,
            user_id: self.user_id,
            company_id: self.company_id,
            client_id: self.client_id,
            client_name: self.client_name,
            scope: AssistantScope::parse(&self.scope).map_err(corrupt)?,
            resource: self.resource,
            created_at: self.created_at,
            last_used_at: self.last_used_at,
            last_refreshed_at: self.last_refreshed_at,
            revoked_at: self.revoked_at,
        })
    }
}

#[derive(sqlx::FromRow)]
struct TokenRow {
    token_id: Uuid,
    kind: String,
    token_hash: String,
    token_created_at: DateTime<Utc>,
    token_expires_at: DateTime<Utc>,
    spent_at: Option<DateTime<Utc>>,
    #[sqlx(flatten)]
    connection: ConnectionRow,
}

fn conflict(table: &str) -> RepositoryError {
    RepositoryError::Conflict(table.to_string())
}

async fn insert_tokens(
    tx: &mut Transaction<'_, Postgres>,
    tokens: &[AssistantToken],
) -> Result<(), RepositoryError> {
    let ids: Vec<Uuid> = tokens.iter().map(|token| token.id).collect();
    let connections: Vec<Uuid> = tokens.iter().map(|token| token.connection_id).collect();
    let kinds: Vec<&str> = tokens.iter().map(|token| token.kind.as_str()).collect();
    let hashes: Vec<&str> = tokens
        .iter()
        .map(|token| token.token_hash.as_str())
        .collect();
    let created: Vec<DateTime<Utc>> = tokens.iter().map(|token| token.created_at).collect();
    let expires: Vec<DateTime<Utc>> = tokens.iter().map(|token| token.expires_at).collect();
    sqlx::query(
        "INSERT INTO auth.assistant_tokens
           (id, connection_id, kind, token_hash, created_at, expires_at)
         SELECT * FROM UNNEST($1::uuid[], $2::uuid[], $3::text[], $4::text[],
                              $5::timestamptz[], $6::timestamptz[])",
    )
    .bind(ids)
    .bind(connections)
    .bind(kinds)
    .bind(hashes)
    .bind(created)
    .bind(expires)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub struct PgAssistantRepository {
    pool: PgPool,
}

impl PgAssistantRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl AssistantRepository for PgAssistantRepository {
    async fn find_authorization(
        &self,
        id: Uuid,
    ) -> Result<Option<AssistantAuthorization>, RepositoryError> {
        sqlx::query_as::<_, AuthorizationRow>(concat!(select_authorizations!(), " WHERE a.id = $1"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(AuthorizationRow::into_authorization)
            .transpose()
    }

    async fn find_authorization_by_code(
        &self,
        code_hash: &SecretHash,
    ) -> Result<Option<AssistantAuthorization>, RepositoryError> {
        sqlx::query_as::<_, AuthorizationRow>(concat!(
            select_authorizations!(),
            " WHERE c.code_hash = $1"
        ))
        .bind(code_hash.as_str())
        .fetch_optional(&self.pool)
        .await?
        .map(AuthorizationRow::into_authorization)
        .transpose()
    }

    async fn register_authorization(
        &self,
        authorization: &AssistantAuthorization,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let params = authorization.params();
        let scopes: Vec<&str> = params.scopes.iter().map(AssistantScope::as_str).collect();
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO auth.assistant_authorizations
               (id, client_id, client_name, redirect_uri, state, code_challenge, scopes,
                resource, created_at, expires_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(authorization.id())
        .bind(&params.client_id)
        .bind(&params.client_name)
        .bind(&params.redirect_uri)
        .bind(&params.state)
        .bind(&params.code_challenge)
        .bind(scopes)
        .bind(&params.resource)
        .bind(authorization.created_at())
        .bind(authorization.expires_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn decide_authorization(
        &self,
        authorization: &AssistantAuthorization,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let Some(decision) = authorization.decision() else {
            return Err(conflict("auth.assistant_authorizations"));
        };
        let mut tx = self.pool.begin().await?;
        let decided = sqlx::query(
            "UPDATE auth.assistant_authorizations SET decided_by = $2, decided_at = $3
             WHERE id = $1 AND decided_by IS NULL",
        )
        .bind(authorization.id())
        .bind(decision.user_id)
        .bind(decision.decided_at)
        .execute(&mut *tx)
        .await?;
        if decided.rows_affected() != 1 {
            return Err(conflict("auth.assistant_authorizations"));
        }
        if let Some(grant) = &decision.grant {
            sqlx::query(
                "INSERT INTO auth.assistant_codes
                   (authorization_id, company_id, scope, code_hash, expires_at)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(authorization.id())
            .bind(grant.company_id)
            .bind(grant.scope.as_str())
            .bind(grant.code_hash.as_str())
            .bind(grant.expires_at)
            .execute(&mut *tx)
            .await?;
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn redeem_code(
        &self,
        authorization: &AssistantAuthorization,
        connection: &AssistantConnection,
        tokens: &[AssistantToken],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let Some(used_at) = authorization.grant().and_then(|grant| grant.used_at) else {
            return Err(conflict("auth.assistant_codes"));
        };
        let mut tx = self.pool.begin().await?;
        let used = sqlx::query(
            "UPDATE auth.assistant_codes SET used_at = $2, connection_id = $3
             WHERE authorization_id = $1 AND used_at IS NULL",
        )
        .bind(authorization.id())
        .bind(used_at)
        .bind(connection.id)
        .execute(&mut *tx)
        .await?;
        if used.rows_affected() != 1 {
            return Err(conflict("auth.assistant_codes"));
        }
        sqlx::query(
            "INSERT INTO auth.assistant_connections
               (id, user_id, company_id, client_id, client_name, scope, resource, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(connection.id)
        .bind(connection.user_id)
        .bind(connection.company_id)
        .bind(&connection.client_id)
        .bind(&connection.client_name)
        .bind(connection.scope.as_str())
        .bind(&connection.resource)
        .bind(connection.created_at)
        .execute(&mut *tx)
        .await?;
        insert_tokens(&mut tx, tokens).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn find_token(
        &self,
        token_hash: &SecretHash,
    ) -> Result<Option<(AssistantToken, AssistantConnection)>, RepositoryError> {
        let row: Option<TokenRow> = sqlx::query_as(
            "SELECT t.id AS token_id, t.kind, t.token_hash, t.created_at AS token_created_at,
                    t.expires_at AS token_expires_at, t.spent_at,
                    c.id, c.user_id, c.company_id, c.client_id, c.client_name, c.scope,
                    c.resource, c.created_at, c.last_used_at, c.last_refreshed_at, c.revoked_at
             FROM auth.assistant_tokens t
             JOIN auth.assistant_connections c ON c.id = t.connection_id
             WHERE t.token_hash = $1",
        )
        .bind(token_hash.as_str())
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let token = AssistantToken {
            id: row.token_id,
            connection_id: row.connection.id,
            kind: TokenKind::parse(&row.kind)
                .ok_or_else(|| conflict("auth.assistant_tokens.kind"))?,
            token_hash: SecretHash::restore(&row.token_hash).map_err(corrupt)?,
            created_at: row.token_created_at,
            expires_at: row.token_expires_at,
            spent_at: row.spent_at,
        };
        Ok(Some((token, row.connection.into_connection()?)))
    }

    async fn rotate(
        &self,
        spent: &AssistantToken,
        tokens: &[AssistantToken],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE auth.assistant_tokens SET spent_at = $2
             WHERE id = $1 AND spent_at IS NULL",
        )
        .bind(spent.id)
        .bind(spent.spent_at)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(conflict("auth.assistant_tokens"));
        }
        insert_tokens(&mut tx, tokens).await?;
        sqlx::query(
            "UPDATE auth.assistant_connections SET last_refreshed_at = $2
             WHERE id = $1 AND revoked_at IS NULL",
        )
        .bind(spent.connection_id)
        .bind(spent.spent_at)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn find_connection(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AssistantConnection>, RepositoryError> {
        sqlx::query_as::<_, ConnectionRow>(concat!(
            select_connections!(),
            " WHERE company_id = $1 AND id = $2 AND revoked_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(ConnectionRow::into_connection)
        .transpose()
    }

    async fn list_connections(
        &self,
        company_id: Uuid,
        user_id: Option<Uuid>,
        page: &PageRequest,
    ) -> Result<Page<AssistantConnection>, RepositoryError> {
        let items = sqlx::query_as::<_, ConnectionRow>(concat!(
            select_connections!(),
            " WHERE company_id = $1 AND revoked_at IS NULL AND ($2::uuid IS NULL OR user_id = $2)
              ORDER BY last_used_at DESC NULLS LAST, created_at DESC, id DESC
              LIMIT $3 OFFSET $4"
        ))
        .bind(company_id)
        .bind(user_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ConnectionRow::into_connection)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.assistant_connections
             WHERE company_id = $1 AND revoked_at IS NULL AND ($2::uuid IS NULL OR user_id = $2)",
        )
        .bind(company_id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn revoke_connection(
        &self,
        id: Uuid,
        revoked_at: DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let revoked = sqlx::query(
            "UPDATE auth.assistant_connections SET revoked_at = $2
             WHERE id = $1 AND revoked_at IS NULL",
        )
        .bind(id)
        .bind(revoked_at)
        .execute(&mut *tx)
        .await?;
        let changed = revoked.rows_affected() == 1;
        if changed {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(changed)
    }

    async fn active_connection_ids(
        &self,
        owner: ConnectionOwner,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        let (sql, id) = match owner {
            ConnectionOwner::Company(id) => (
                "SELECT id FROM auth.assistant_connections
                 WHERE company_id = $1 AND revoked_at IS NULL ORDER BY id",
                id,
            ),
            ConnectionOwner::User(id) => (
                "SELECT id FROM auth.assistant_connections
                 WHERE user_id = $1 AND revoked_at IS NULL ORDER BY id",
                id,
            ),
        };
        Ok(sqlx::query_scalar(sql)
            .bind(id)
            .fetch_all(&self.pool)
            .await?)
    }

    async fn revoke_connections(
        &self,
        owner: ConnectionOwner,
        revoked_at: DateTime<Utc>,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let (sql, id) = match owner {
            ConnectionOwner::Company(id) => (
                "UPDATE auth.assistant_connections SET revoked_at = $2
                 WHERE company_id = $1 AND revoked_at IS NULL",
                id,
            ),
            ConnectionOwner::User(id) => (
                "UPDATE auth.assistant_connections SET revoked_at = $2
                 WHERE user_id = $1 AND revoked_at IS NULL",
                id,
            ),
        };
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        let revoked = sqlx::query(sql)
            .bind(id)
            .bind(revoked_at)
            .execute(&mut *tx)
            .await?;
        if revoked.rows_affected() > 0 {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn count_connections(&self, owner: ConnectionOwner) -> Result<i64, RepositoryError> {
        let (sql, id) = match owner {
            ConnectionOwner::Company(id) => (
                "SELECT count(*) FROM auth.assistant_connections WHERE company_id = $1",
                id,
            ),
            ConnectionOwner::User(id) => (
                "SELECT count(*) FROM auth.assistant_connections WHERE user_id = $1",
                id,
            ),
        };
        Ok(sqlx::query_scalar(sql)
            .bind(id)
            .fetch_one(&self.pool)
            .await?)
    }

    async fn purge_connections(
        &self,
        owner: ConnectionOwner,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let (connections, authorizations, id) = match owner {
            ConnectionOwner::Company(id) => (
                "DELETE FROM auth.assistant_connections WHERE company_id = $1",
                "DELETE FROM auth.assistant_authorizations WHERE id IN (
                   SELECT authorization_id FROM auth.assistant_codes WHERE company_id = $1)",
                id,
            ),
            ConnectionOwner::User(id) => (
                "DELETE FROM auth.assistant_connections WHERE user_id = $1",
                "DELETE FROM auth.assistant_authorizations WHERE decided_by = $1",
                id,
            ),
        };
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        let purged = sqlx::query(connections).bind(id).execute(&mut *tx).await?;
        sqlx::query(authorizations)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if purged.rows_affected() > 0 {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }

    async fn count_stale(&self, before: DateTime<Utc>) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM auth.assistant_authorizations WHERE created_at < $1)
                  + (SELECT count(*) FROM auth.assistant_tokens WHERE expires_at < $1)
             + (SELECT count(*) FROM auth.assistant_confirmations WHERE expires_at < $1)",
        )
        .bind(before)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn clean_up(
        &self,
        before: DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM auth.assistant_authorizations WHERE created_at < $1")
            .bind(before)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM auth.assistant_tokens WHERE expires_at < $1")
            .bind(before)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM auth.assistant_confirmations WHERE expires_at < $1")
            .bind(before)
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use shared_kernel::Caller;

    use super::*;
    use crate::application::usecases::fixtures::{
        allowed_authorization, connection, pending_authorization, token,
    };
    use crate::infra::database::testing::{migrate, outbox_types};

    fn action() -> ActionPerformed {
        ActionPerformed::new(
            &Caller::system(None),
            "auth.assistant.test",
            "assistant_connection",
            Uuid::now_v7(),
        )
    }

    async fn opened(
        repository: &PgAssistantRepository,
        user_id: Uuid,
        company_id: Uuid,
    ) -> (AssistantConnection, Vec<(String, AssistantToken)>) {
        let mut authorization =
            allowed_authorization(user_id, company_id, &Uuid::now_v7().to_string());
        repository
            .register_authorization(&authorization, &action())
            .await
            .unwrap();
        repository
            .decide_authorization(&authorization, &action())
            .await
            .unwrap();
        let connection = connection(user_id, company_id);
        authorization
            .redeem(connection.id, shared_kernel::now())
            .unwrap();
        let tokens = vec![
            token(&connection, TokenKind::Access),
            token(&connection, TokenKind::Refresh),
        ];
        let stored: Vec<AssistantToken> = tokens.iter().map(|(_, token)| token.clone()).collect();
        repository
            .redeem_code(&authorization, &connection, &stored, &action())
            .await
            .unwrap();
        (connection, tokens)
    }

    #[sqlx::test(migrations = false)]
    async fn an_authorization_round_trips_through_its_decision_and_code(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let pending = pending_authorization();
        repository
            .register_authorization(&pending, &action())
            .await
            .unwrap();
        assert_eq!(
            repository.find_authorization(pending.id()).await.unwrap(),
            Some(pending.clone())
        );

        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut allowed = pending.clone();
        allowed
            .allow(
                user_id,
                company_id,
                AssistantScope::Read,
                SecretHash::of("code"),
                shared_kernel::now(),
            )
            .unwrap();
        repository
            .decide_authorization(&allowed, &action())
            .await
            .unwrap();

        let found = repository
            .find_authorization_by_code(&SecretHash::of("code"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.id(), allowed.id());
        assert_eq!(found.grant().unwrap().company_id, company_id);
        assert!(matches!(
            repository.decide_authorization(&allowed, &action()).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert_eq!(outbox_types(&pool).await.len(), 2);
    }

    #[sqlx::test(migrations = false)]
    async fn a_code_opens_one_connection_only(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut authorization = allowed_authorization(user_id, company_id, "c");
        repository
            .register_authorization(&authorization, &action())
            .await
            .unwrap();
        repository
            .decide_authorization(&authorization, &action())
            .await
            .unwrap();
        let first = connection(user_id, company_id);
        authorization
            .redeem(first.id, shared_kernel::now())
            .unwrap();
        let tokens = [token(&first, TokenKind::Access).1];
        repository
            .redeem_code(&authorization, &first, &tokens, &action())
            .await
            .unwrap();

        let second = connection(user_id, company_id);
        assert!(matches!(
            repository
                .redeem_code(
                    &authorization,
                    &second,
                    &[token(&second, TokenKind::Access).1],
                    &action()
                )
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        let found = repository
            .find_authorization(authorization.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.grant().unwrap().connection_id, Some(first.id));
    }

    #[sqlx::test(migrations = false)]
    async fn finds_a_token_with_its_connection_and_rotates_it_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (connection, tokens) = opened(&repository, Uuid::now_v7(), Uuid::now_v7()).await;
        let (refresh_text, _) = &tokens[1];

        let (mut refresh, found) = repository
            .find_token(&SecretHash::of(refresh_text))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found, connection);
        assert_eq!(refresh.kind, TokenKind::Refresh);

        refresh.spent_at = Some(shared_kernel::now());
        let next = [token(&connection, TokenKind::Refresh).1];
        repository.rotate(&refresh, &next, &action()).await.unwrap();
        assert!(matches!(
            repository.rotate(&refresh, &next, &action()).await,
            Err(RepositoryError::Conflict(_))
        ));
        let (spent, after) = repository
            .find_token(&SecretHash::of(refresh_text))
            .await
            .unwrap()
            .unwrap();
        assert!(spent.spent_at.is_some());
        assert!(after.last_refreshed_at.is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn lists_active_connections_and_revokes_them(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (ana, beto, company_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let (mine, _) = opened(&repository, ana, company_id).await;
        let (theirs, _) = opened(&repository, beto, company_id).await;
        opened(&repository, ana, Uuid::now_v7()).await;
        let page = PageRequest::new(None, None).unwrap();

        let own = repository
            .list_connections(company_id, Some(ana), &page)
            .await
            .unwrap();
        let all = repository
            .list_connections(company_id, None, &page)
            .await
            .unwrap();
        assert_eq!(own.items, std::slice::from_ref(&mine));
        assert_eq!(all.total, 2);

        assert!(
            repository
                .revoke_connection(mine.id, shared_kernel::now(), &action())
                .await
                .unwrap()
        );
        assert!(
            !repository
                .revoke_connection(mine.id, shared_kernel::now(), &action())
                .await
                .unwrap()
        );
        assert_eq!(
            repository
                .find_connection(company_id, mine.id)
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            repository
                .active_connection_ids(ConnectionOwner::Company(company_id))
                .await
                .unwrap(),
            [theirs.id]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn revokes_and_purges_by_owner_once_per_event(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        opened(&repository, user_id, company_id).await;
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.assistant.CompanyRemoved",
        };

        assert!(
            repository
                .revoke_connections(
                    ConnectionOwner::User(user_id),
                    shared_kernel::now(),
                    &action(),
                    &entry
                )
                .await
                .unwrap()
        );
        assert!(
            !repository
                .revoke_connections(
                    ConnectionOwner::User(user_id),
                    shared_kernel::now(),
                    &action(),
                    &entry
                )
                .await
                .unwrap()
        );
        assert_eq!(
            repository
                .count_connections(ConnectionOwner::User(user_id))
                .await
                .unwrap(),
            1
        );

        let purge = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.assistant.CompanyPurged",
        };
        assert!(
            repository
                .purge_connections(ConnectionOwner::Company(company_id), &action(), &purge)
                .await
                .unwrap()
        );
        assert_eq!(
            repository
                .count_connections(ConnectionOwner::Company(company_id))
                .await
                .unwrap(),
            0
        );
        let left: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM auth.assistant_tokens)
                  + (SELECT count(*) FROM auth.assistant_authorizations)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(left, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn cleans_up_old_requests_and_expired_tokens(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        opened(&repository, Uuid::now_v7(), Uuid::now_v7()).await;
        let later = shared_kernel::now() + TimeDelta::days(31);

        assert_eq!(
            repository
                .count_stale(shared_kernel::now() - TimeDelta::hours(1))
                .await
                .unwrap(),
            0
        );
        assert_eq!(repository.count_stale(later).await.unwrap(), 3);
        repository.clean_up(later, &action()).await.unwrap();
        assert_eq!(repository.count_stale(later).await.unwrap(), 0);
    }
}
