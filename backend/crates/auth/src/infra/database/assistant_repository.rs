use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::{INBOX, corrupt, retryable};
use crate::application::repositories::traits::assistant_repository::{
    AssistantRepository, CompanyConnection, ConnectionOwner, ConnectionsEnd, RowRemoval,
};
use crate::enterprise::entities::assistant_authorization::{
    AssistantAuthorization, AssistantAuthorizationRecord, AuthorizationParams, Decision, Grant,
    GrantCompany,
};
use crate::enterprise::entities::assistant_connection::{
    AssistantConnection, AssistantToken, CompanyRemoval, CompanyRemovalReason, ConnectionCompany,
    RevokeReason, TokenKind,
};
use crate::enterprise::value_objects::assistant_scope::AssistantScope;
use crate::enterprise::value_objects::secret::SecretHash;

macro_rules! select_authorizations {
    () => {
        "SELECT a.id, a.client_id, a.client_name, a.redirect_uri, a.state, a.code_challenge,
                a.scopes, a.resource, a.created_at, a.expires_at, a.decided_by, a.decided_at,
                c.code_hash, c.expires_at AS code_expires_at, c.used_at, c.connection_id,
                COALESCE((SELECT array_agg(k.company_id ORDER BY k.company_id)
                          FROM auth.assistant_code_companies k
                          WHERE k.authorization_id = a.id), '{}') AS company_ids,
                COALESCE((SELECT array_agg(k.scope ORDER BY k.company_id)
                          FROM auth.assistant_code_companies k
                          WHERE k.authorization_id = a.id), '{}') AS company_scopes
         FROM auth.assistant_authorizations a
         LEFT JOIN auth.assistant_codes c ON c.authorization_id = a.id"
    };
}

macro_rules! connection_columns {
    () => {
        "c.id, c.user_id, c.client_id, c.client_name, c.redirect_uri, c.resource, c.created_at,
         c.last_used_at, c.last_refreshed_at, c.revoked_at, c.revoked_reason"
    };
}

macro_rules! row_columns {
    () => {
        "r.id AS row_id, r.connection_id, r.company_id, r.scope, r.added_at,
         r.last_used_at AS row_last_used_at, r.removed_at, r.removed_by, r.removed_reason"
    };
}

const REPOINT_MIRROR: &str = "UPDATE auth.assistant_connections c
     SET (company_id, scope) = (
       SELECT r.company_id, r.scope FROM auth.assistant_connection_companies r
       WHERE r.connection_id = c.id AND r.removed_at IS NULL
       ORDER BY r.added_at, r.id LIMIT 1)
     WHERE c.id = ANY($1)";

const REVOKE_EMPTY: &str = "UPDATE auth.assistant_connections c
     SET revoked_at = $2, revoked_reason = 'no_company'
     WHERE c.id = ANY($1) AND c.revoked_at IS NULL
       AND NOT EXISTS (SELECT 1 FROM auth.assistant_connection_companies r
                       WHERE r.connection_id = c.id AND r.removed_at IS NULL)";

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
    code_hash: Option<String>,
    code_expires_at: Option<DateTime<Utc>>,
    used_at: Option<DateTime<Utc>>,
    connection_id: Option<Uuid>,
    company_ids: Vec<Uuid>,
    company_scopes: Vec<String>,
}

impl AuthorizationRow {
    fn into_authorization(self) -> Result<AssistantAuthorization, RepositoryError> {
        let grant = match (self.code_hash, self.code_expires_at) {
            (Some(code_hash), Some(expires_at)) => Some(Grant {
                companies: self
                    .company_ids
                    .iter()
                    .zip(&self.company_scopes)
                    .map(|(company_id, scope)| {
                        Ok(GrantCompany {
                            company_id: *company_id,
                            scope: AssistantScope::parse(scope).map_err(corrupt)?,
                        })
                    })
                    .collect::<Result<_, RepositoryError>>()?,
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
    client_id: String,
    client_name: String,
    redirect_uri: Option<String>,
    resource: String,
    created_at: DateTime<Utc>,
    last_used_at: Option<DateTime<Utc>>,
    last_refreshed_at: Option<DateTime<Utc>>,
    revoked_at: Option<DateTime<Utc>>,
    revoked_reason: Option<String>,
}

impl ConnectionRow {
    fn into_connection(
        self,
        companies: Vec<ConnectionCompany>,
    ) -> Result<AssistantConnection, RepositoryError> {
        Ok(AssistantConnection {
            id: self.id,
            user_id: self.user_id,
            client_id: self.client_id,
            client_name: self.client_name,
            redirect_uri: self.redirect_uri,
            resource: self.resource,
            created_at: self.created_at,
            last_used_at: self.last_used_at,
            last_refreshed_at: self.last_refreshed_at,
            revoked_at: self.revoked_at,
            revoked_reason: self
                .revoked_reason
                .map(|reason| {
                    RevokeReason::parse(&reason)
                        .ok_or_else(|| conflict("auth.assistant_connections.revoked_reason"))
                })
                .transpose()?,
            companies,
        })
    }
}

#[derive(sqlx::FromRow)]
struct CompanyRow {
    row_id: Uuid,
    connection_id: Uuid,
    company_id: Uuid,
    scope: String,
    added_at: DateTime<Utc>,
    row_last_used_at: Option<DateTime<Utc>>,
    removed_at: Option<DateTime<Utc>>,
    removed_by: Option<Uuid>,
    removed_reason: Option<String>,
}

impl CompanyRow {
    fn into_company(self) -> Result<ConnectionCompany, RepositoryError> {
        Ok(ConnectionCompany {
            id: self.row_id,
            company_id: self.company_id,
            scope: AssistantScope::parse(&self.scope).map_err(corrupt)?,
            added_at: self.added_at,
            last_used_at: self.row_last_used_at,
            removed_at: self.removed_at,
            removed_by: self.removed_by,
            removed_reason: self
                .removed_reason
                .map(|reason| {
                    CompanyRemovalReason::parse(&reason)
                        .ok_or_else(|| conflict("auth.assistant_connection_companies.reason"))
                })
                .transpose()?,
        })
    }
}

#[derive(sqlx::FromRow)]
struct CompanyConnectionRow {
    #[sqlx(flatten)]
    connection: ConnectionRow,
    #[sqlx(flatten)]
    company: CompanyRow,
    other_companies: i64,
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

async fn enqueue_all(
    tx: &mut Transaction<'_, Postgres>,
    actions: &[ActionPerformed],
) -> Result<(), RepositoryError> {
    for action in actions {
        outbox::enqueue(tx, action, &[]).await?;
    }
    Ok(())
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

async fn insert_companies(
    tx: &mut Transaction<'_, Postgres>,
    connection: &AssistantConnection,
) -> Result<(), RepositoryError> {
    let ids: Vec<Uuid> = connection.companies.iter().map(|row| row.id).collect();
    let companies: Vec<Uuid> = connection
        .companies
        .iter()
        .map(|row| row.company_id)
        .collect();
    let scopes: Vec<&str> = connection
        .companies
        .iter()
        .map(|row| row.scope.as_str())
        .collect();
    let added: Vec<DateTime<Utc>> = connection
        .companies
        .iter()
        .map(|row| row.added_at)
        .collect();
    sqlx::query(
        "INSERT INTO auth.assistant_connection_companies
           (id, connection_id, company_id, scope, added_at)
         SELECT id, $2, company_id, scope, added_at
         FROM UNNEST($1::uuid[], $3::uuid[], $4::text[], $5::timestamptz[])
           AS t (id, company_id, scope, added_at)",
    )
    .bind(ids)
    .bind(connection.id)
    .bind(companies)
    .bind(scopes)
    .bind(added)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE auth.assistant_connections c SET ever_multi_company = true
         WHERE c.id = $1 AND NOT c.ever_multi_company
           AND (SELECT count(*) FROM auth.assistant_connection_companies r
                WHERE r.connection_id = c.id) > 1",
    )
    .bind(connection.id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn lock_connections(
    tx: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    active_only: bool,
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT c.id FROM auth.assistant_connections c
         WHERE EXISTS (SELECT 1 FROM auth.assistant_connection_companies r
                       WHERE r.connection_id = c.id AND r.company_id = $1
                         AND (NOT $2 OR r.removed_at IS NULL))
           AND (NOT $2 OR c.revoked_at IS NULL)
         ORDER BY c.id
         FOR UPDATE",
    )
    .bind(company_id)
    .bind(active_only)
    .fetch_all(&mut **tx)
    .await?)
}

async fn purge_company_rows(
    tx: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
) -> Result<Vec<Uuid>, RepositoryError> {
    let ids = lock_connections(tx, company_id, false).await?;
    sqlx::query(
        "DELETE FROM auth.assistant_connection_companies
         WHERE connection_id = ANY($1) AND company_id = $2",
    )
    .bind(&ids)
    .bind(company_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(REPOINT_MIRROR)
        .bind(&ids)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "DELETE FROM auth.assistant_connections c
         WHERE c.id = ANY($1)
           AND NOT EXISTS (SELECT 1 FROM auth.assistant_connection_companies r
                           WHERE r.connection_id = c.id)",
    )
    .bind(&ids)
    .execute(&mut **tx)
    .await?;
    Ok(ids)
}

pub struct PgAssistantRepository {
    pool: PgPool,
}

impl PgAssistantRepository {
    async fn redeem_code_in_tx(
        &self,
        authorization: &AssistantAuthorization,
        connection: &AssistantConnection,
        tokens: &[AssistantToken],
        replaced: &[Uuid],
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        let Some(used_at) = authorization.grant().and_then(|grant| grant.used_at) else {
            return Err(conflict("auth.assistant_codes"));
        };
        let mut tx = self.pool.begin().await?;
        let redirect_uri = connection.redirect_uri.as_deref().unwrap_or_default();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!(
                "auth.assistant_connections.replace:{}:{}:{}:{}",
                connection.user_id, connection.client_id, redirect_uri, connection.resource
            ))
            .execute(&mut *tx)
            .await?;
        let mut replaceable: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM auth.assistant_connections
             WHERE user_id = $1 AND client_id = $2 AND redirect_uri = $3 AND resource = $4
               AND revoked_at IS NULL AND id <> $5
             ORDER BY id
             FOR UPDATE",
        )
        .bind(connection.user_id)
        .bind(&connection.client_id)
        .bind(redirect_uri)
        .bind(&connection.resource)
        .bind(connection.id)
        .fetch_all(&mut *tx)
        .await?;
        let mut expected = replaced.to_vec();
        replaceable.sort_unstable();
        expected.sort_unstable();
        expected.dedup();
        if replaceable != expected {
            return Err(conflict("auth.assistant_connections"));
        }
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
        let consented: Vec<Uuid> = sqlx::query_scalar(
            "SELECT company_id FROM auth.assistant_code_companies WHERE authorization_id = $1",
        )
        .bind(authorization.id())
        .fetch_all(&mut *tx)
        .await?;
        let mut kept = connection.clone();
        kept.companies
            .retain(|company| consented.contains(&company.company_id));
        if kept.companies.is_empty() {
            return Err(conflict("auth.assistant_code_companies"));
        }
        let actions: Vec<ActionPerformed> = actions
            .iter()
            .filter(|action| {
                action.company_id.is_none_or(|company_id| {
                    consented.contains(&company_id)
                        || !connection
                            .companies
                            .iter()
                            .any(|company| company.company_id == company_id)
                })
            })
            .cloned()
            .collect();
        let connection = &kept;
        sqlx::query(
            "UPDATE auth.assistant_connections SET revoked_at = $2, revoked_reason = 'replaced'
             WHERE id = ANY($1) AND revoked_at IS NULL
               AND user_id = $3 AND client_id = $4 AND redirect_uri = $5 AND resource = $6",
        )
        .bind(&replaceable)
        .bind(connection.created_at)
        .bind(connection.user_id)
        .bind(&connection.client_id)
        .bind(redirect_uri)
        .bind(&connection.resource)
        .execute(&mut *tx)
        .await?;
        let mirror = connection.mirror();
        sqlx::query(
            "INSERT INTO auth.assistant_connections
               (id, user_id, company_id, client_id, client_name, scope, resource, created_at,
                redirect_uri)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(connection.id)
        .bind(connection.user_id)
        .bind(mirror.map(|company| company.company_id))
        .bind(&connection.client_id)
        .bind(&connection.client_name)
        .bind(mirror.map(|company| company.scope.as_str()))
        .bind(&connection.resource)
        .bind(connection.created_at)
        .bind(&connection.redirect_uri)
        .execute(&mut *tx)
        .await?;
        insert_companies(&mut tx, connection).await?;
        insert_tokens(&mut tx, tokens).await?;
        enqueue_all(&mut tx, &actions).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn rotate_in_tx(
        &self,
        spent: &AssistantToken,
        tokens: &[AssistantToken],
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let revoked: Option<Option<DateTime<Utc>>> = sqlx::query_scalar(
            "SELECT revoked_at FROM auth.assistant_connections WHERE id = $1 FOR UPDATE",
        )
        .bind(spent.connection_id)
        .fetch_optional(&mut *tx)
        .await?;
        if !matches!(revoked, Some(None)) {
            return Err(conflict("auth.assistant_connections"));
        }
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
        enqueue_all(&mut tx, actions).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge_connections_in_tx(
        &self,
        owner: ConnectionOwner,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        let purged = match owner {
            ConnectionOwner::Company(company_id) => {
                let mut ids = purge_company_rows(&mut tx, company_id).await?;
                let codes: Vec<Uuid> = sqlx::query_scalar(
                    "SELECT k.authorization_id FROM auth.assistant_codes k
                     WHERE k.company_id = $1
                        OR EXISTS (SELECT 1 FROM auth.assistant_code_companies r
                                   WHERE r.authorization_id = k.authorization_id
                                     AND r.company_id = $1)
                     ORDER BY k.authorization_id
                     FOR UPDATE",
                )
                .bind(company_id)
                .fetch_all(&mut *tx)
                .await?;
                ids.extend(purge_company_rows(&mut tx, company_id).await?);
                sqlx::query("DELETE FROM auth.assistant_confirmations WHERE company_id = $1")
                    .bind(company_id)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query(
                    "DELETE FROM auth.assistant_code_companies
                     WHERE authorization_id = ANY($1) AND company_id = $2",
                )
                .bind(&codes)
                .bind(company_id)
                .execute(&mut *tx)
                .await?;
                sqlx::query(
                    "UPDATE auth.assistant_codes k
                     SET (company_id, scope) = (
                       SELECT r.company_id, r.scope FROM auth.assistant_code_companies r
                       WHERE r.authorization_id = k.authorization_id
                       ORDER BY r.company_id LIMIT 1)
                     WHERE k.authorization_id = ANY($1)",
                )
                .bind(&codes)
                .execute(&mut *tx)
                .await?;
                sqlx::query(
                    "DELETE FROM auth.assistant_authorizations a
                     WHERE a.id = ANY($1)
                       AND NOT EXISTS (SELECT 1 FROM auth.assistant_code_companies r
                                       WHERE r.authorization_id = a.id)",
                )
                .bind(&codes)
                .execute(&mut *tx)
                .await?;
                ids.len() as u64
            }
            ConnectionOwner::User(user_id) => {
                let purged =
                    sqlx::query("DELETE FROM auth.assistant_connections WHERE user_id = $1")
                        .bind(user_id)
                        .execute(&mut *tx)
                        .await?
                        .rows_affected();
                sqlx::query("DELETE FROM auth.assistant_authorizations WHERE decided_by = $1")
                    .bind(user_id)
                    .execute(&mut *tx)
                    .await?;
                purged
            }
        };
        if purged > 0 {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn with_companies(
        &self,
        rows: Vec<ConnectionRow>,
    ) -> Result<Vec<AssistantConnection>, RepositoryError> {
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let companies = sqlx::query_as::<_, CompanyRow>(concat!(
            "SELECT ",
            row_columns!(),
            " FROM auth.assistant_connection_companies r
              WHERE r.connection_id = ANY($1)
              ORDER BY r.added_at, r.id"
        ))
        .bind(&ids)
        .fetch_all(&self.pool)
        .await?;
        let mut grouped: Vec<(Uuid, ConnectionCompany)> = companies
            .into_iter()
            .map(|row| Ok((row.connection_id, row.into_company()?)))
            .collect::<Result<_, RepositoryError>>()?;
        rows.into_iter()
            .map(|row| {
                let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut grouped)
                    .into_iter()
                    .partition(|(connection_id, _)| *connection_id == row.id);
                grouped = rest;
                row.into_connection(mine.into_iter().map(|(_, company)| company).collect())
            })
            .collect()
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
        actions: &[ActionPerformed],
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
            let mirror = grant.companies.first();
            sqlx::query(
                "INSERT INTO auth.assistant_codes
                   (authorization_id, company_id, scope, code_hash, expires_at)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(authorization.id())
            .bind(mirror.map(|company| company.company_id))
            .bind(mirror.map(|company| company.scope.as_str()))
            .bind(grant.code_hash.as_str())
            .bind(grant.expires_at)
            .execute(&mut *tx)
            .await?;
            let companies: Vec<Uuid> = grant
                .companies
                .iter()
                .map(|company| company.company_id)
                .collect();
            let scopes: Vec<&str> = grant
                .companies
                .iter()
                .map(|company| company.scope.as_str())
                .collect();
            sqlx::query(
                "INSERT INTO auth.assistant_code_companies (authorization_id, company_id, scope)
                 SELECT $1, company_id, scope
                 FROM UNNEST($2::uuid[], $3::text[]) AS t (company_id, scope)",
            )
            .bind(authorization.id())
            .bind(companies)
            .bind(scopes)
            .execute(&mut *tx)
            .await?;
        }
        enqueue_all(&mut tx, actions).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn redeem_code(
        &self,
        authorization: &AssistantAuthorization,
        connection: &AssistantConnection,
        tokens: &[AssistantToken],
        replaced: &[Uuid],
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        self.redeem_code_in_tx(authorization, connection, tokens, replaced, actions)
            .await
            .map_err(retryable)
    }

    async fn find_token(
        &self,
        token_hash: &SecretHash,
    ) -> Result<Option<(AssistantToken, AssistantConnection)>, RepositoryError> {
        let row: Option<TokenRow> = sqlx::query_as(concat!(
            "SELECT t.id AS token_id, t.kind, t.token_hash, t.created_at AS token_created_at,
                    t.expires_at AS token_expires_at, t.spent_at, ",
            connection_columns!(),
            " FROM auth.assistant_tokens t
              JOIN auth.assistant_connections c ON c.id = t.connection_id
              WHERE t.token_hash = $1"
        ))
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
        let connection = self
            .with_companies(vec![row.connection])
            .await?
            .pop()
            .ok_or_else(|| conflict("auth.assistant_connections"))?;
        Ok(Some((token, connection)))
    }

    async fn rotate(
        &self,
        spent: &AssistantToken,
        tokens: &[AssistantToken],
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        self.rotate_in_tx(spent, tokens, actions)
            .await
            .map_err(retryable)
    }

    async fn find_connection(
        &self,
        id: Uuid,
    ) -> Result<Option<AssistantConnection>, RepositoryError> {
        let rows = sqlx::query_as::<_, ConnectionRow>(concat!(
            "SELECT ",
            connection_columns!(),
            " FROM auth.assistant_connections c WHERE c.id = $1"
        ))
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        Ok(self.with_companies(rows).await?.pop())
    }

    async fn find_replaceable(
        &self,
        user_id: Uuid,
        client_id: &str,
        redirect_uri: &str,
        resource: &str,
    ) -> Result<Vec<AssistantConnection>, RepositoryError> {
        let rows = sqlx::query_as::<_, ConnectionRow>(concat!(
            "SELECT ",
            connection_columns!(),
            " FROM auth.assistant_connections c
              WHERE c.user_id = $1 AND c.client_id = $2 AND c.redirect_uri = $3
                AND c.resource = $4 AND c.revoked_at IS NULL
              ORDER BY c.created_at, c.id"
        ))
        .bind(user_id)
        .bind(client_id)
        .bind(redirect_uri)
        .bind(resource)
        .fetch_all(&self.pool)
        .await?;
        self.with_companies(rows).await
    }

    async fn list_own_connections(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<AssistantConnection>, RepositoryError> {
        let rows = sqlx::query_as::<_, ConnectionRow>(concat!(
            "SELECT ",
            connection_columns!(),
            " FROM auth.assistant_connections c
              WHERE c.user_id = $1 AND c.revoked_at IS NULL
              ORDER BY c.last_used_at DESC NULLS LAST, c.created_at DESC, c.id DESC
              LIMIT $2 OFFSET $3"
        ))
        .bind(user_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.assistant_connections
             WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page {
            items: self.with_companies(rows).await?,
            total,
        })
    }

    async fn list_company_connections(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CompanyConnection>, RepositoryError> {
        let items = sqlx::query_as::<_, CompanyConnectionRow>(concat!(
            "SELECT ",
            connection_columns!(),
            ", ",
            row_columns!(),
            ", (SELECT count(*) FROM auth.assistant_connection_companies o
                 WHERE o.connection_id = c.id AND o.removed_at IS NULL AND o.id <> r.id)
                 AS other_companies
              FROM auth.assistant_connection_companies r
              JOIN auth.assistant_connections c ON c.id = r.connection_id
              WHERE r.company_id = $1 AND r.removed_at IS NULL AND c.revoked_at IS NULL
              ORDER BY r.last_used_at DESC NULLS LAST, c.created_at DESC, c.id DESC
              LIMIT $2 OFFSET $3"
        ))
        .bind(company_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            Ok(CompanyConnection {
                connection: row
                    .connection
                    .into_connection(vec![row.company.into_company()?])?,
                other_companies: row.other_companies,
            })
        })
        .collect::<Result<_, RepositoryError>>()?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.assistant_connection_companies r
             JOIN auth.assistant_connections c ON c.id = r.connection_id
             WHERE r.company_id = $1 AND r.removed_at IS NULL AND c.revoked_at IS NULL",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn revoke_connection(
        &self,
        connection: &AssistantConnection,
        actions: &[ActionPerformed],
    ) -> Result<bool, RepositoryError> {
        let (Some(revoked_at), Some(reason)) = (connection.revoked_at, connection.revoked_reason)
        else {
            return Err(conflict("auth.assistant_connections"));
        };
        let mut tx = self.pool.begin().await?;
        let revoked = sqlx::query(
            "UPDATE auth.assistant_connections SET revoked_at = $2, revoked_reason = $3
             WHERE id = $1 AND revoked_at IS NULL",
        )
        .bind(connection.id)
        .bind(revoked_at)
        .bind(reason.as_str())
        .execute(&mut *tx)
        .await?;
        let changed = revoked.rows_affected() == 1;
        if changed {
            enqueue_all(&mut tx, actions).await?;
        }
        tx.commit().await?;
        Ok(changed)
    }

    async fn remove_company(
        &self,
        removal: &RowRemoval,
        remove_action: &ActionPerformed,
        revoke_action: &ActionPerformed,
    ) -> Result<CompanyRemoval, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let locked: Option<Option<DateTime<Utc>>> = sqlx::query_scalar(
            "SELECT revoked_at FROM auth.assistant_connections WHERE id = $1 FOR UPDATE",
        )
        .bind(removal.connection_id)
        .fetch_optional(&mut *tx)
        .await?;
        if !matches!(locked, Some(None)) {
            return Ok(CompanyRemoval::NotActive);
        }
        let removed = sqlx::query(
            "UPDATE auth.assistant_connection_companies
             SET removed_at = $4, removed_by = $5, removed_reason = $6
             WHERE id = $1 AND connection_id = $2 AND removed_at IS NULL
               AND ($3::uuid IS NULL OR company_id = $3)",
        )
        .bind(removal.row_id)
        .bind(removal.connection_id)
        .bind(removal.only_company)
        .bind(removal.removed_at)
        .bind(removal.removed_by)
        .bind(removal.reason.as_str())
        .execute(&mut *tx)
        .await?;
        if removed.rows_affected() != 1 {
            return Ok(CompanyRemoval::NotActive);
        }
        outbox::enqueue(&mut tx, remove_action, &[]).await?;
        let ids = [removal.connection_id];
        sqlx::query(REPOINT_MIRROR)
            .bind(&ids[..])
            .execute(&mut *tx)
            .await?;
        let revoked = sqlx::query(REVOKE_EMPTY)
            .bind(&ids[..])
            .bind(removal.removed_at)
            .execute(&mut *tx)
            .await?;
        let result = if revoked.rows_affected() == 1 {
            outbox::enqueue(&mut tx, revoke_action, &[]).await?;
            CompanyRemoval::ConnectionRevoked
        } else {
            CompanyRemoval::Removed
        };
        tx.commit().await?;
        Ok(result)
    }

    async fn active_connection_ids(
        &self,
        owner: ConnectionOwner,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        let (sql, id) = match owner {
            ConnectionOwner::Company(id) => (
                "SELECT c.id FROM auth.assistant_connections c
                 WHERE c.revoked_at IS NULL
                   AND EXISTS (SELECT 1 FROM auth.assistant_connection_companies r
                               WHERE r.connection_id = c.id AND r.company_id = $1
                                 AND r.removed_at IS NULL)
                 ORDER BY c.id",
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
        end: ConnectionsEnd,
        revoked_at: DateTime<Utc>,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        let changed = match end {
            ConnectionsEnd::UserRemoved(user_id) => sqlx::query(
                "UPDATE auth.assistant_connections
                 SET revoked_at = $2, revoked_reason = 'user_removed'
                 WHERE user_id = $1 AND revoked_at IS NULL",
            )
            .bind(user_id)
            .bind(revoked_at)
            .execute(&mut *tx)
            .await?
            .rows_affected(),
            ConnectionsEnd::CompanyLeft(company_id, reason) => {
                let ids = lock_connections(&mut tx, company_id, true).await?;
                let removed = sqlx::query(
                    "UPDATE auth.assistant_connection_companies
                     SET removed_at = $3, removed_reason = $4
                     WHERE connection_id = ANY($1) AND company_id = $2 AND removed_at IS NULL",
                )
                .bind(&ids)
                .bind(company_id)
                .bind(revoked_at)
                .bind(reason.as_str())
                .execute(&mut *tx)
                .await?
                .rows_affected();
                sqlx::query(REPOINT_MIRROR)
                    .bind(&ids)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query(REVOKE_EMPTY)
                    .bind(&ids)
                    .bind(revoked_at)
                    .execute(&mut *tx)
                    .await?;
                removed
            }
        };
        if changed > 0 {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn count_connections(&self, owner: ConnectionOwner) -> Result<i64, RepositoryError> {
        let (sql, id) = match owner {
            ConnectionOwner::Company(id) => (
                "SELECT count(DISTINCT connection_id) FROM auth.assistant_connection_companies
                 WHERE company_id = $1",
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
        self.purge_connections_in_tx(owner, action, entry)
            .await
            .map_err(retryable)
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
    use crate::application::usecases::fixtures::{connection_in, pending_authorization, token};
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
        companies: &[(Uuid, AssistantScope)],
        replaced: &[Uuid],
    ) -> (AssistantConnection, Vec<(String, AssistantToken)>) {
        let (authorization, connection, tokens) = exchange(repository, user_id, companies).await;
        let stored: Vec<AssistantToken> = tokens.iter().map(|(_, token)| token.clone()).collect();
        repository
            .redeem_code(&authorization, &connection, &stored, replaced, &[action()])
            .await
            .unwrap();
        (connection, tokens)
    }

    async fn exchange(
        repository: &PgAssistantRepository,
        user_id: Uuid,
        companies: &[(Uuid, AssistantScope)],
    ) -> (
        AssistantAuthorization,
        AssistantConnection,
        Vec<(String, AssistantToken)>,
    ) {
        let mut authorization = granted_by(repository, user_id, companies).await;
        let connection = connection_in(user_id, companies);
        authorization
            .redeem(connection.id, shared_kernel::now())
            .unwrap();
        let tokens = vec![
            token(&connection, TokenKind::Access),
            token(&connection, TokenKind::Refresh),
        ];
        (authorization, connection, tokens)
    }

    async fn granted(
        repository: &PgAssistantRepository,
        companies: &[(Uuid, AssistantScope)],
    ) -> AssistantAuthorization {
        granted_by(repository, Uuid::now_v7(), companies).await
    }

    async fn granted_by(
        repository: &PgAssistantRepository,
        user_id: Uuid,
        companies: &[(Uuid, AssistantScope)],
    ) -> AssistantAuthorization {
        let mut authorization = AssistantAuthorization::new(
            AuthorizationParams {
                scopes: vec![AssistantScope::Read, AssistantScope::Full],
                ..crate::application::usecases::fixtures::authorization_params()
            },
            shared_kernel::now(),
        )
        .unwrap();
        repository
            .register_authorization(&authorization, &action())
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
                shared_kernel::now(),
            )
            .unwrap();
        repository
            .decide_authorization(&authorization, &[action()])
            .await
            .unwrap();
        authorization
    }

    async fn active_connections(pool: &PgPool, user_id: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM auth.assistant_connections
             WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(user_id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn mirror(pool: &PgPool, id: Uuid) -> (Option<Uuid>, Option<String>) {
        sqlx::query_as("SELECT company_id, scope FROM auth.assistant_connections WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    fn removal(connection: &AssistantConnection, index: usize) -> RowRemoval {
        RowRemoval {
            connection_id: connection.id,
            row_id: connection.companies[index].id,
            only_company: None,
            reason: CompanyRemovalReason::MembershipLost,
            removed_by: None,
            removed_at: shared_kernel::now(),
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_authorization_round_trips_with_every_consented_company(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let pending = AssistantAuthorization::new(
            AuthorizationParams {
                scopes: vec![AssistantScope::Read, AssistantScope::Full],
                ..crate::application::usecases::fixtures::authorization_params()
            },
            shared_kernel::now(),
        )
        .unwrap();
        repository
            .register_authorization(&pending, &action())
            .await
            .unwrap();
        assert_eq!(
            repository.find_authorization(pending.id()).await.unwrap(),
            Some(pending.clone())
        );

        let (first, second) = (Uuid::now_v7(), Uuid::now_v7());
        let mut companies = vec![
            GrantCompany {
                company_id: first,
                scope: AssistantScope::Full,
            },
            GrantCompany {
                company_id: second,
                scope: AssistantScope::Read,
            },
        ];
        let mut allowed = pending.clone();
        allowed
            .allow(
                Uuid::now_v7(),
                companies.clone(),
                SecretHash::of("code"),
                shared_kernel::now(),
            )
            .unwrap();
        repository
            .decide_authorization(&allowed, &[action(), action()])
            .await
            .unwrap();

        let found = repository
            .find_authorization_by_code(&SecretHash::of("code"))
            .await
            .unwrap()
            .unwrap();
        let mut stored = found.grant().unwrap().companies.clone();
        stored.sort_by_key(|company| company.company_id);
        companies.sort_by_key(|company| company.company_id);
        assert_eq!(stored, companies);
        let code_mirror: (Option<Uuid>, Option<String>) = sqlx::query_as(
            "SELECT company_id, scope FROM auth.assistant_codes WHERE authorization_id = $1",
        )
        .bind(allowed.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(code_mirror, (Some(first), Some("full".to_string())));
        assert!(matches!(
            repository.decide_authorization(&allowed, &[action()]).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert_eq!(outbox_types(&pool).await.len(), 3);
    }

    #[sqlx::test(migrations = false)]
    async fn a_code_opens_one_connection_with_its_rows_and_the_mirror_on_the_first(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (farm, merchant) = (Uuid::now_v7(), Uuid::now_v7());
        let (connection, tokens) = opened(
            &repository,
            Uuid::now_v7(),
            &[
                (farm, AssistantScope::Full),
                (merchant, AssistantScope::Read),
            ],
            &[],
        )
        .await;

        let found = repository.find_connection(connection.id).await.unwrap();
        assert_eq!(found, Some(connection.clone()));
        assert_eq!(
            mirror(&pool, connection.id).await,
            (Some(farm), Some("full".to_string()))
        );
        let (_, by_token) = repository
            .find_token(&SecretHash::of(&tokens[1].0))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(by_token, connection);
    }

    #[sqlx::test(migrations = false)]
    async fn the_exchange_revokes_the_replaced_connections_in_the_same_transaction(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let company = [(Uuid::now_v7(), AssistantScope::Read)];
        let (previous, _) = opened(&repository, user_id, &company, &[]).await;

        let replaceable = repository
            .find_replaceable(
                user_id,
                &previous.client_id,
                previous.redirect_uri.as_deref().unwrap(),
                &previous.resource,
            )
            .await
            .unwrap();
        assert_eq!(replaceable, std::slice::from_ref(&previous));
        let (current, _) = opened(&repository, user_id, &company, &[previous.id]).await;

        let replaced = repository
            .find_connection(previous.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(replaced.revoked_reason, Some(RevokeReason::Replaced));
        assert!(
            !repository
                .find_connection(current.id)
                .await
                .unwrap()
                .unwrap()
                .is_revoked()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn parallel_exchanges_from_a_stale_lookup_leave_one_active_connection(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let company = [(Uuid::now_v7(), AssistantScope::Read)];
        let (previous, _) = opened(&repository, user_id, &company, &[]).await;
        let first = exchange(&repository, user_id, &company).await;
        let second = exchange(&repository, user_id, &company).await;
        let stored = |tokens: &[(String, AssistantToken)]| -> Vec<AssistantToken> {
            tokens.iter().map(|(_, token)| token.clone()).collect()
        };
        let (first_tokens, second_tokens) = (stored(&first.2), stored(&second.2));
        let replaced = [previous.id];
        let (first_actions, second_actions) = ([action()], [action()]);

        let (a, b) = tokio::join!(
            repository.redeem_code(&first.0, &first.1, &first_tokens, &replaced, &first_actions),
            repository.redeem_code(
                &second.0,
                &second.1,
                &second_tokens,
                &replaced,
                &second_actions
            ),
        );

        assert_eq!(
            [&a, &b].iter().filter(|result| result.is_ok()).count(),
            1,
            "{a:?} {b:?}"
        );
        assert!(
            [&a, &b]
                .iter()
                .any(|result| matches!(result, Err(RepositoryError::Conflict(_))))
        );
        assert_eq!(active_connections(&pool, user_id).await, 1);
        let loser = if a.is_ok() { &second } else { &first };
        assert_eq!(repository.find_connection(loser.1.id).await.unwrap(), None);
        let code_used: Option<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT used_at FROM auth.assistant_codes WHERE authorization_id = $1",
        )
        .bind(loser.0.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(code_used, None);

        let late = exchange(&repository, user_id, &company).await;
        assert!(matches!(
            repository
                .redeem_code(&late.0, &late.1, &stored(&late.2), &[], &[action()])
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        assert_eq!(active_connections(&pool, user_id).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn removing_a_row_repoints_the_mirror_and_the_last_one_revokes_and_nulls_it(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (farm, merchant) = (Uuid::now_v7(), Uuid::now_v7());
        let (connection, _) = opened(
            &repository,
            Uuid::now_v7(),
            &[
                (farm, AssistantScope::Full),
                (merchant, AssistantScope::Read),
            ],
            &[],
        )
        .await;

        let first = repository
            .remove_company(&removal(&connection, 0), &action(), &action())
            .await
            .unwrap();
        assert_eq!(first, CompanyRemoval::Removed);
        assert_eq!(
            mirror(&pool, connection.id).await,
            (Some(merchant), Some("read".to_string()))
        );
        let owner_elsewhere = RowRemoval {
            only_company: Some(farm),
            ..removal(&connection, 1)
        };
        assert_eq!(
            repository
                .remove_company(&owner_elsewhere, &action(), &action())
                .await
                .unwrap(),
            CompanyRemoval::NotActive
        );

        let last = repository
            .remove_company(&removal(&connection, 1), &action(), &action())
            .await
            .unwrap();
        assert_eq!(last, CompanyRemoval::ConnectionRevoked);
        assert_eq!(mirror(&pool, connection.id).await, (None, None));
        let after = repository
            .find_connection(connection.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(after.revoked_reason, Some(RevokeReason::NoCompany));
        assert_eq!(
            after.companies[0].removed_reason,
            Some(CompanyRemovalReason::MembershipLost)
        );
        let old_shape: Result<(Uuid, String), sqlx::Error> = sqlx::query_as(
            "SELECT company_id, scope FROM auth.assistant_connections WHERE id = $1",
        )
        .bind(connection.id)
        .fetch_one(&pool)
        .await;
        assert!(old_shape.is_err());
        assert_eq!(outbox_types(&pool).await.len(), 6);
    }

    #[sqlx::test(migrations = false)]
    async fn concurrent_removals_of_the_last_rows_revoke_the_connection_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (connection, tokens) = opened(
            &repository,
            Uuid::now_v7(),
            &[
                (Uuid::now_v7(), AssistantScope::Read),
                (Uuid::now_v7(), AssistantScope::Read),
            ],
            &[],
        )
        .await;
        let revoke = ActionPerformed::new(
            &Caller::system(None),
            "auth.assistant_connection.revoke",
            "assistant_connection",
            connection.id,
        );

        for _ in 0..2 {
            let first = removal(&connection, 0);
            let second = removal(&connection, 1);
            let (one, other) = (
                PgAssistantRepository::new(pool.clone()),
                PgAssistantRepository::new(pool.clone()),
            );
            let (remove, revoke_one, revoke_other) = (action(), revoke.clone(), revoke.clone());
            let (a, b) = tokio::join!(
                one.remove_company(&first, &remove, &revoke_one),
                other.remove_company(&second, &remove, &revoke_other),
            );
            let results = [a.unwrap(), b.unwrap()];
            assert!(
                results.contains(&CompanyRemoval::ConnectionRevoked)
                    || results
                        .iter()
                        .all(|result| *result == CompanyRemoval::NotActive)
            );
        }

        let revokes: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events
             WHERE payload::text LIKE '%auth.assistant_connection.revoke%'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(revokes, 1);
        assert_eq!(
            crate::infra::database::queries::authenticate_assistant_token(&pool, &tokens[0].0)
                .await
                .unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_owner_view_is_filtered_by_company_in_sql_and_never_names_the_others(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (ana, farm, merchant) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let (shared, _) = opened(
            &repository,
            ana,
            &[
                (farm, AssistantScope::Full),
                (merchant, AssistantScope::Read),
            ],
            &[],
        )
        .await;
        let (authorization, mut only_farm, tokens) =
            exchange(&repository, ana, &[(farm, AssistantScope::Read)]).await;
        only_farm.redirect_uri = Some("http://localhost:3118/callback".to_string());
        let stored: Vec<AssistantToken> = tokens.into_iter().map(|(_, token)| token).collect();
        repository
            .redeem_code(&authorization, &only_farm, &stored, &[], &[action()])
            .await
            .unwrap();
        let page = PageRequest::new(None, None).unwrap();

        let owner = repository
            .list_company_connections(merchant, &page)
            .await
            .unwrap();
        let own = repository.list_own_connections(ana, &page).await.unwrap();

        assert_eq!(owner.total, 1);
        let found = &owner.items[0];
        assert_eq!(found.connection.id, shared.id);
        assert_eq!(found.other_companies, 1);
        assert_eq!(found.connection.companies.len(), 1);
        assert_eq!(found.connection.companies[0].company_id, merchant);
        assert!(!format!("{found:?}").contains(&farm.to_string()));
        assert_eq!(own.total, 2);
        let mut ids: Vec<Uuid> = own.items.iter().map(|connection| connection.id).collect();
        ids.sort();
        let mut expected = vec![shared.id, only_farm.id];
        expected.sort();
        assert_eq!(ids, expected);
        assert!(
            own.items
                .iter()
                .any(|connection| connection.companies.len() == 2)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_leaving_removes_its_rows_and_revokes_connections_left_empty_once(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (farm, merchant) = (Uuid::now_v7(), Uuid::now_v7());
        let (shared, _) = opened(
            &repository,
            Uuid::now_v7(),
            &[
                (farm, AssistantScope::Full),
                (merchant, AssistantScope::Read),
            ],
            &[],
        )
        .await;
        let (only_merchant, _) = opened(
            &repository,
            Uuid::now_v7(),
            &[(merchant, AssistantScope::Read)],
            &[],
        )
        .await;
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.assistant.CompanyAssistantDisabled",
        };
        let end = ConnectionsEnd::CompanyLeft(merchant, CompanyRemovalReason::CompanyDisabled);

        assert!(
            repository
                .revoke_connections(end, shared_kernel::now(), &action(), &entry)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .revoke_connections(end, shared_kernel::now(), &action(), &entry)
                .await
                .unwrap()
        );

        let shared = repository
            .find_connection(shared.id)
            .await
            .unwrap()
            .unwrap();
        assert!(!shared.is_revoked());
        assert_eq!(
            shared.companies[1].removed_reason,
            Some(CompanyRemovalReason::CompanyDisabled)
        );
        assert_eq!(mirror(&pool, shared.id).await.0, Some(farm));
        let emptied = repository
            .find_connection(only_merchant.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(emptied.revoked_reason, Some(RevokeReason::NoCompany));
        assert_eq!(mirror(&pool, emptied.id).await, (None, None));
        assert_eq!(
            repository
                .active_connection_ids(ConnectionOwner::Company(merchant))
                .await
                .unwrap(),
            Vec::<Uuid>::new()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_user_loses_every_connection(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let (connection, _) = opened(
            &repository,
            user_id,
            &[(Uuid::now_v7(), AssistantScope::Read)],
            &[],
        )
        .await;
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.assistant.UserRemoved",
        };

        repository
            .revoke_connections(
                ConnectionsEnd::UserRemoved(user_id),
                shared_kernel::now(),
                &action(),
                &entry,
            )
            .await
            .unwrap();

        assert_eq!(
            repository
                .find_connection(connection.id)
                .await
                .unwrap()
                .unwrap()
                .revoked_reason,
            Some(RevokeReason::UserRemoved)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_company_deletes_its_rows_and_confirmations_and_connections_left_without_rows(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (farm, merchant) = (Uuid::now_v7(), Uuid::now_v7());
        let (shared, _) = opened(
            &repository,
            Uuid::now_v7(),
            &[
                (merchant, AssistantScope::Read),
                (farm, AssistantScope::Full),
            ],
            &[],
        )
        .await;
        let (only_merchant, _) = opened(
            &repository,
            Uuid::now_v7(),
            &[(merchant, AssistantScope::Read)],
            &[],
        )
        .await;
        for company_id in [merchant, farm] {
            sqlx::query(
                "INSERT INTO auth.assistant_confirmations
                   (id, token_hash, batch_sha256, user_id, company_id, connection_id, tool,
                    item_count, created_at, expires_at)
                 VALUES ($1, $2, 'b', $3, $4, $5, 'preview_write', 1, now(), now() + interval '1 hour')",
            )
            .bind(Uuid::now_v7())
            .bind(Uuid::now_v7().to_string())
            .bind(shared.user_id)
            .bind(company_id)
            .bind(shared.id)
            .execute(&pool)
            .await
            .unwrap();
        }
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.assistant.CompanyPurged",
        };
        assert_eq!(
            repository
                .count_connections(ConnectionOwner::Company(merchant))
                .await
                .unwrap(),
            2
        );

        assert!(
            repository
                .purge_connections(ConnectionOwner::Company(merchant), &action(), &entry)
                .await
                .unwrap()
        );

        let kept = repository
            .find_connection(shared.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(kept.companies.len(), 1);
        assert_eq!(kept.companies[0].company_id, farm);
        assert_eq!(
            mirror(&pool, shared.id).await,
            (Some(farm), Some("full".to_string()))
        );
        assert_eq!(
            repository.find_connection(only_merchant.id).await.unwrap(),
            None
        );
        let confirmations: Vec<Uuid> =
            sqlx::query_scalar("SELECT company_id FROM auth.assistant_confirmations")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(confirmations, [farm]);
        let tokens: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.assistant_tokens WHERE connection_id = $1",
        )
        .bind(only_merchant.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(tokens, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_company_keeps_the_other_companies_of_a_shared_authorization(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (farm, merchant) = (Uuid::now_v7(), Uuid::now_v7());
        let (first, second) = if merchant < farm {
            (merchant, farm)
        } else {
            (farm, merchant)
        };
        let shared = granted(
            &repository,
            &[
                (first, AssistantScope::Read),
                (second, AssistantScope::Full),
            ],
        )
        .await;
        let only_merchant = granted(&repository, &[(merchant, AssistantScope::Read)]).await;
        let only_farm = granted(&repository, &[(farm, AssistantScope::Full)]).await;
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.assistant.CompanyPurged",
        };

        assert!(
            repository
                .purge_connections(ConnectionOwner::Company(merchant), &action(), &entry)
                .await
                .unwrap()
        );

        let kept = repository
            .find_authorization(shared.id())
            .await
            .unwrap()
            .unwrap();
        let companies: Vec<Uuid> = kept
            .grant()
            .unwrap()
            .companies
            .iter()
            .map(|company| company.company_id)
            .collect();
        assert_eq!(companies, [farm]);
        let code_mirror: (Option<Uuid>, Option<String>) = sqlx::query_as(
            "SELECT company_id, scope FROM auth.assistant_codes WHERE authorization_id = $1",
        )
        .bind(shared.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        let farm_scope = if farm == first { "read" } else { "full" };
        assert_eq!(code_mirror, (Some(farm), Some(farm_scope.to_string())));
        assert_eq!(
            repository
                .find_authorization(only_merchant.id())
                .await
                .unwrap(),
            None
        );
        assert!(
            repository
                .find_authorization(only_farm.id())
                .await
                .unwrap()
                .is_some()
        );
        let merchant_rows: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.assistant_code_companies WHERE company_id = $1",
        )
        .bind(merchant)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(merchant_rows, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_company_catches_a_connection_redeemed_while_it_waits_for_the_codes(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let merchant = Uuid::now_v7();
        let pending = granted(&repository, &[(merchant, AssistantScope::Read)]).await;
        let mut redeem = pool.begin().await.unwrap();
        sqlx::query("UPDATE auth.assistant_codes SET used_at = NULL WHERE authorization_id = $1")
            .bind(pending.id())
            .execute(&mut *redeem)
            .await
            .unwrap();

        let purge = tokio::spawn({
            let pool = pool.clone();
            async move {
                PgAssistantRepository::new(pool)
                    .purge_connections(
                        ConnectionOwner::Company(merchant),
                        &action(),
                        &InboxEntry {
                            event_id: Uuid::now_v7(),
                            subscriber: "auth.assistant.CompanyPurged",
                        },
                    )
                    .await
            }
        });
        let mut waiting = false;
        for _ in 0..200 {
            let blocked: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'
                   AND query LIKE '%FROM auth.assistant_codes k%'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if blocked > 0 {
                waiting = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        assert!(waiting, "the purge never waited for the code lock");

        let opened = connection_in(Uuid::now_v7(), &[(merchant, AssistantScope::Read)]);
        sqlx::query(
            "INSERT INTO auth.assistant_connections
               (id, user_id, company_id, client_id, client_name, scope, resource, created_at,
                redirect_uri)
             VALUES ($1, $2, $3, $4, $5, 'read', $6, $7, $8)",
        )
        .bind(opened.id)
        .bind(opened.user_id)
        .bind(merchant)
        .bind(&opened.client_id)
        .bind(&opened.client_name)
        .bind(&opened.resource)
        .bind(opened.created_at)
        .bind(&opened.redirect_uri)
        .execute(&mut *redeem)
        .await
        .unwrap();
        insert_companies(&mut redeem, &opened).await.unwrap();
        redeem.commit().await.unwrap();

        assert!(purge.await.unwrap().unwrap());
        assert_eq!(repository.find_connection(opened.id).await.unwrap(), None);
        assert_eq!(
            repository.find_authorization(pending.id()).await.unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_redeem_after_a_purge_opens_rows_only_for_the_companies_still_consented(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (farm, merchant) = (Uuid::now_v7(), Uuid::now_v7());
        let consent = [
            (farm, AssistantScope::Full),
            (merchant, AssistantScope::Read),
        ];
        let mut both = granted(&repository, &consent).await;
        let mut only_merchant = granted(&repository, &consent).await;
        assert!(
            repository
                .purge_connections(
                    ConnectionOwner::Company(merchant),
                    &action(),
                    &InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "auth.assistant.CompanyPurged",
                    },
                )
                .await
                .unwrap()
        );
        let per_company = |company_id: Uuid| ActionPerformed {
            company_id: Some(company_id),
            ..action()
        };
        let events = || async {
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM outbox.events")
                .fetch_one(&pool)
                .await
                .unwrap()
        };

        let user_id = Uuid::now_v7();
        let connection = connection_in(user_id, &consent);
        both.redeem(connection.id, shared_kernel::now()).unwrap();
        let tokens = [token(&connection, TokenKind::Access).1];
        let before = events().await;
        repository
            .redeem_code(
                &both,
                &connection,
                &tokens,
                &[],
                &[per_company(farm), per_company(merchant)],
            )
            .await
            .unwrap();

        let opened = repository
            .find_connection(connection.id)
            .await
            .unwrap()
            .unwrap();
        let companies: Vec<Uuid> = opened
            .companies
            .iter()
            .map(|company| company.company_id)
            .collect();
        assert_eq!(companies, [farm]);
        assert_eq!(
            mirror(&pool, connection.id).await,
            (Some(farm), Some("full".to_string()))
        );
        assert_eq!(events().await, before + 1);

        let lost_farm = connection_in(Uuid::now_v7(), &[(merchant, AssistantScope::Read)]);
        only_merchant
            .redeem(lost_farm.id, shared_kernel::now())
            .unwrap();
        assert!(matches!(
            repository
                .redeem_code(
                    &only_merchant,
                    &lost_farm,
                    &[token(&lost_farm, TokenKind::Access).1],
                    &[],
                    &[per_company(merchant)],
                )
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        assert_eq!(
            repository.find_connection(lost_farm.id).await.unwrap(),
            None
        );
        let code_used: Option<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT used_at FROM auth.assistant_codes WHERE authorization_id = $1",
        )
        .bind(only_merchant.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(code_used, None);
    }

    #[sqlx::test(migrations = false)]
    async fn rotating_a_token_of_a_revoked_connection_is_refused(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (connection, tokens) = opened(
            &repository,
            Uuid::now_v7(),
            &[(Uuid::now_v7(), AssistantScope::Read)],
            &[],
        )
        .await;
        let (refresh_text, _) = &tokens[1];
        let (mut refresh, _) = repository
            .find_token(&SecretHash::of(refresh_text))
            .await
            .unwrap()
            .unwrap();
        let mut revoked = connection.clone();
        revoked.revoke(RevokeReason::Member, shared_kernel::now());
        assert!(
            repository
                .revoke_connection(&revoked, &[action()])
                .await
                .unwrap()
        );

        refresh.spent_at = Some(shared_kernel::now());
        let next = [token(&connection, TokenKind::Refresh).1];
        assert!(matches!(
            repository.rotate(&refresh, &next, &[action()]).await,
            Err(RepositoryError::Conflict(_))
        ));
        let (unspent, after) = repository
            .find_token(&SecretHash::of(refresh_text))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(unspent.spent_at, None);
        assert_eq!(after.last_refreshed_at, None);
        let issued: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.assistant_tokens WHERE connection_id = $1",
        )
        .bind(connection.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(issued, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn finds_a_token_with_its_connection_and_rotates_it_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (connection, tokens) = opened(
            &repository,
            Uuid::now_v7(),
            &[(Uuid::now_v7(), AssistantScope::Read)],
            &[],
        )
        .await;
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
        repository
            .rotate(&refresh, &next, &[action()])
            .await
            .unwrap();
        assert!(matches!(
            repository.rotate(&refresh, &next, &[action()]).await,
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
    async fn revokes_a_whole_connection_once_with_its_reason(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let (mut connection, _) = opened(
            &repository,
            Uuid::now_v7(),
            &[(Uuid::now_v7(), AssistantScope::Read)],
            &[],
        )
        .await;
        connection.revoke(RevokeReason::OauthRevoke, shared_kernel::now());

        assert!(
            repository
                .revoke_connection(&connection, &[action()])
                .await
                .unwrap()
        );
        assert!(
            !repository
                .revoke_connection(&connection, &[action()])
                .await
                .unwrap()
        );
        assert_eq!(
            repository
                .find_connection(connection.id)
                .await
                .unwrap()
                .unwrap()
                .revoked_reason,
            Some(RevokeReason::OauthRevoke)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn cleans_up_old_requests_and_expired_tokens(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        opened(
            &repository,
            Uuid::now_v7(),
            &[(Uuid::now_v7(), AssistantScope::Read)],
            &[],
        )
        .await;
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

    #[sqlx::test(migrations = false)]
    async fn a_pending_request_still_round_trips(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantRepository::new(pool.clone());
        let pending = pending_authorization();
        repository
            .register_authorization(&pending, &action())
            .await
            .unwrap();

        assert_eq!(
            repository.find_authorization(pending.id()).await.unwrap(),
            Some(pending)
        );
    }
}

#[cfg(test)]
mod migration_tests {
    use sqlx::AssertSqlSafe;

    use super::*;
    use crate::infra::database::testing::migrate;

    const UP: &str = include_str!(
        "../../../migrations/20261028180000_create_assistant_connection_companies.up.sql"
    );
    const DOWN: &str = include_str!(
        "../../../migrations/20261028180000_create_assistant_connection_companies.down.sql"
    );

    async fn run(pool: &PgPool, sql: &str) -> Result<(), sqlx::Error> {
        sqlx::raw_sql(AssertSqlSafe(sql.to_string()))
            .execute(pool)
            .await
            .map(|_| ())
    }

    async fn old_connection(
        pool: &PgPool,
        scope: &str,
        last_used: bool,
        revoked: bool,
    ) -> (Uuid, Uuid) {
        let (id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO auth.assistant_connections
               (id, user_id, company_id, client_id, client_name, scope, resource, created_at,
                last_used_at, revoked_at)
             VALUES ($1, $2, $3, 'https://claude.ai/c', 'Claude', $4, 'https://mcp',
                     now() - interval '1 day',
                     CASE WHEN $5 THEN now() - interval '1 hour' END,
                     CASE WHEN $6 THEN now() END)",
        )
        .bind(id)
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(scope)
        .bind(last_used)
        .bind(revoked)
        .execute(pool)
        .await
        .unwrap();
        (id, company_id)
    }

    async fn old_code(pool: &PgPool, scope: &str, connection_id: Option<Uuid>) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO auth.assistant_authorizations
               (id, client_id, client_name, redirect_uri, code_challenge, scopes, resource,
                created_at, expires_at, decided_by, decided_at)
             VALUES ($1, 'https://claude.ai/c', 'Claude', 'https://claude.ai/cb', 'x',
                     ARRAY['read'], 'https://mcp', now(), now() + interval '10 minutes',
                     $2, now())",
        )
        .bind(id)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO auth.assistant_codes
               (authorization_id, company_id, scope, code_hash, expires_at, used_at, connection_id)
             VALUES ($1, $2, $3, $4, now() + interval '1 minute',
                     CASE WHEN $5::uuid IS NULL THEN NULL ELSE now() END, $5)",
        )
        .bind(id)
        .bind(Uuid::now_v7())
        .bind(scope)
        .bind(id.to_string())
        .bind(connection_id)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    async fn count(pool: &PgPool, sql: &str) -> i64 {
        sqlx::query_scalar(AssertSqlSafe(sql.to_string()))
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_backfill_gives_each_connection_one_row_with_its_values(pool: PgPool) {
        migrate(&pool).await;
        run(&pool, DOWN).await.unwrap();
        let read = old_connection(&pool, "read", true, false).await;
        let partners = old_connection(&pool, "partners_titles", false, false).await;
        let full_revoked = old_connection(&pool, "full", true, true).await;
        let pending = old_code(&pool, "read", None).await;
        let retired = old_code(&pool, "partners_titles", None).await;
        let used = old_code(&pool, "read", Some(read.0)).await;

        run(&pool, UP).await.unwrap();

        for ((id, company_id), scope) in [
            (read, "read"),
            (partners, "partners_titles"),
            (full_revoked, "full"),
        ] {
            let row: (Uuid, String, bool, bool) = sqlx::query_as(
                "SELECT r.company_id, r.scope,
                        r.added_at = c.created_at,
                        r.last_used_at IS NOT DISTINCT FROM c.last_used_at
                 FROM auth.assistant_connection_companies r
                 JOIN auth.assistant_connections c ON c.id = r.connection_id
                 WHERE r.connection_id = $1 AND r.removed_at IS NULL",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(row, (company_id, scope.to_string(), true, true));
        }
        assert_eq!(
            count(
                &pool,
                "SELECT count(*) FROM auth.assistant_connection_companies"
            )
            .await,
            3
        );
        let codes: Vec<Uuid> =
            sqlx::query_scalar("SELECT authorization_id FROM auth.assistant_code_companies")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(codes, [pending]);
        assert!(!codes.contains(&retired) && !codes.contains(&used));
        let redirect: Option<String> =
            sqlx::query_scalar("SELECT redirect_uri FROM auth.assistant_connections WHERE id = $1")
                .bind(read.0)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(redirect.as_deref(), Some("https://claude.ai/cb"));
        assert_eq!(
            count(
                &pool,
                "SELECT count(*) FROM auth.assistant_connections WHERE revoked_reason IS NOT NULL"
            )
            .await,
            0
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_down_refuses_while_a_connection_has_several_rows_or_a_null_mirror(pool: PgPool) {
        migrate(&pool).await;
        let (id, _) = old_connection(&pool, "read", false, false).await;
        for _ in 0..2 {
            sqlx::query(
                "INSERT INTO auth.assistant_connection_companies
                   (id, connection_id, company_id, scope, added_at)
                 VALUES ($1, $2, $3, 'read', now())",
            )
            .bind(Uuid::now_v7())
            .bind(id)
            .bind(Uuid::now_v7())
            .execute(&pool)
            .await
            .unwrap();
        }

        assert!(run(&pool, DOWN).await.is_err());
        assert_eq!(
            count(
                &pool,
                "SELECT count(*) FROM auth.assistant_connection_companies"
            )
            .await,
            2
        );

        sqlx::query("DELETE FROM auth.assistant_connection_companies")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE auth.assistant_connections
             SET company_id = NULL, scope = NULL, revoked_at = now(), revoked_reason = 'no_company'",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert!(run(&pool, DOWN).await.is_err());
        assert_eq!(
            count(
                &pool,
                "SELECT count(*) FROM auth.assistant_connections WHERE revoked_reason IS NOT NULL"
            )
            .await,
            1
        );

        sqlx::query("DELETE FROM auth.assistant_connections")
            .execute(&pool)
            .await
            .unwrap();
        run(&pool, DOWN).await.unwrap();
        assert_eq!(
            count(
                &pool,
                "SELECT count(*) FROM information_schema.tables
                 WHERE table_schema = 'auth' AND table_name LIKE 'assistant_%_companies'"
            )
            .await,
            0
        );
        run(&pool, UP).await.unwrap();
    }
}
