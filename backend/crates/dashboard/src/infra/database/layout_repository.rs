use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use shared_kernel::events::InboxEntry;
use shared_kernel::{DomainError, RepositoryError, inbox, outbox};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::application::document;
use crate::application::repositories::{
    CountAudit, LayoutRepository, PurgeTarget, ResetAudit, SaveAudit, Saved,
};
use crate::enterprise::entities::SavedLayout;
use crate::enterprise::value_objects::{Layout, Scope};

const INBOX: &str = "dashboard.inbox";

const FIND_MEMBER: &str = "
SELECT id, layout, version, created_at, updated_at FROM dashboard.member_layouts
WHERE company_id = $1 AND user_id = $2";
const LOCK_MEMBER: &str = "
SELECT id, layout, version, created_at, updated_at FROM dashboard.member_layouts
WHERE company_id = $1 AND user_id = $2 FOR UPDATE";
const INSERT_MEMBER: &str = "
INSERT INTO dashboard.member_layouts (company_id, user_id, id, layout, version, created_at, updated_at)
VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (company_id, user_id) DO NOTHING";
const UPDATE_MEMBER: &str = "
UPDATE dashboard.member_layouts SET layout = $3, version = $4, updated_at = $5
WHERE company_id = $1 AND user_id = $2 AND version = $6";
const DELETE_MEMBER: &str = "
DELETE FROM dashboard.member_layouts WHERE company_id = $1 AND user_id = $2
RETURNING id, layout, version, created_at, updated_at";

const FIND_COMPANY: &str = "
SELECT id, layout, version, created_at, updated_at FROM dashboard.company_layouts
WHERE company_id = $1";
const LOCK_COMPANY: &str = "
SELECT id, layout, version, created_at, updated_at FROM dashboard.company_layouts
WHERE company_id = $1 FOR UPDATE";
const INSERT_COMPANY: &str = "
INSERT INTO dashboard.company_layouts (company_id, id, layout, version, created_at, updated_at)
VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (company_id) DO NOTHING";
const UPDATE_COMPANY: &str = "
UPDATE dashboard.company_layouts SET layout = $2, version = $3, updated_at = $4
WHERE company_id = $1 AND version = $5";
const DELETE_COMPANY: &str = "
DELETE FROM dashboard.company_layouts WHERE company_id = $1
RETURNING id, layout, version, created_at, updated_at";

const PURGE_MEMBER: &str = "
DELETE FROM dashboard.member_layouts WHERE company_id = $1 AND user_id = $2 AND updated_at <= $3";
const PURGE_USER: &str = "DELETE FROM dashboard.member_layouts WHERE user_id = $1";
const PURGE_COMPANY_MEMBERS: &str = "DELETE FROM dashboard.member_layouts WHERE company_id = $1";
const PURGE_COMPANY_DEFAULT: &str = "DELETE FROM dashboard.company_layouts WHERE company_id = $1";

#[derive(FromRow)]
struct LayoutRow {
    id: Uuid,
    layout: Value,
    version: i32,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

impl LayoutRow {
    fn restore(self, company_id: Uuid, scope: Scope) -> Result<SavedLayout, RepositoryError> {
        Ok(SavedLayout::restore(
            self.id,
            company_id,
            scope,
            document::parse(&self.layout).map_err(corrupt)?,
            self.version,
            self.created_at,
            self.updated_at,
        ))
    }
}

pub(crate) struct PgLayoutRepository {
    pool: PgPool,
}

impl PgLayoutRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

async fn read(
    conn: &mut PgConnection,
    company_id: Uuid,
    scope: Scope,
    lock: bool,
) -> Result<Option<SavedLayout>, RepositoryError> {
    let row = match scope {
        Scope::Member(user_id) => {
            sqlx::query_as::<_, LayoutRow>(if lock { LOCK_MEMBER } else { FIND_MEMBER })
                .bind(company_id)
                .bind(user_id)
                .persistent(false)
                .fetch_optional(&mut *conn)
                .await?
        }
        Scope::Company => {
            sqlx::query_as::<_, LayoutRow>(if lock { LOCK_COMPANY } else { FIND_COMPANY })
                .bind(company_id)
                .persistent(false)
                .fetch_optional(&mut *conn)
                .await?
        }
    };
    row.map(|r| r.restore(company_id, scope)).transpose()
}

async fn insert(conn: &mut PgConnection, saved: &SavedLayout) -> Result<u64, RepositoryError> {
    let layout = document::to_json(saved.layout());
    let result = match saved.scope() {
        Scope::Member(user_id) => {
            sqlx::query(INSERT_MEMBER)
                .bind(saved.company_id())
                .bind(user_id)
                .bind(saved.id())
                .bind(layout)
                .bind(saved.version())
                .bind(saved.created_at())
                .bind(saved.updated_at())
                .persistent(false)
                .execute(&mut *conn)
                .await?
        }
        Scope::Company => {
            sqlx::query(INSERT_COMPANY)
                .bind(saved.company_id())
                .bind(saved.id())
                .bind(layout)
                .bind(saved.version())
                .bind(saved.created_at())
                .bind(saved.updated_at())
                .persistent(false)
                .execute(&mut *conn)
                .await?
        }
    };
    Ok(result.rows_affected())
}

async fn update(
    conn: &mut PgConnection,
    saved: &SavedLayout,
    expected: i32,
) -> Result<u64, RepositoryError> {
    let layout = document::to_json(saved.layout());
    let result = match saved.scope() {
        Scope::Member(user_id) => {
            sqlx::query(UPDATE_MEMBER)
                .bind(saved.company_id())
                .bind(user_id)
                .bind(layout)
                .bind(saved.version())
                .bind(saved.updated_at())
                .bind(expected)
                .persistent(false)
                .execute(&mut *conn)
                .await?
        }
        Scope::Company => {
            sqlx::query(UPDATE_COMPANY)
                .bind(saved.company_id())
                .bind(layout)
                .bind(saved.version())
                .bind(saved.updated_at())
                .bind(expected)
                .persistent(false)
                .execute(&mut *conn)
                .await?
        }
    };
    Ok(result.rows_affected())
}

#[async_trait]
impl LayoutRepository for PgLayoutRepository {
    async fn find(
        &self,
        company_id: Uuid,
        scope: Scope,
    ) -> Result<Option<SavedLayout>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        read(&mut conn, company_id, scope, false).await
    }

    async fn save(
        &self,
        company_id: Uuid,
        scope: Scope,
        layout: Layout,
        expected_version: Option<i32>,
        now: DateTime<Utc>,
        audit: SaveAudit,
    ) -> Result<Saved, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let previous = read(&mut tx, company_id, scope, true).await?;
        let saved = match (&previous, expected_version) {
            (None, None) => {
                let saved = SavedLayout::new(company_id, scope, layout, now);
                if insert(&mut tx, &saved).await? == 0 {
                    return Ok(Saved::Changed);
                }
                saved
            }
            (Some(previous), Some(version)) if previous.version() == version => {
                let saved = previous.replaced(layout, now);
                if update(&mut tx, &saved, version).await? == 0 {
                    return Ok(Saved::Changed);
                }
                saved
            }
            _ => return Ok(Saved::Changed),
        };
        let action = audit(previous.as_ref(), &saved);
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(Saved::Done(saved))
    }

    async fn reset(
        &self,
        company_id: Uuid,
        scope: Scope,
        audit: ResetAudit,
    ) -> Result<Option<SavedLayout>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let row = match scope {
            Scope::Member(user_id) => {
                sqlx::query_as::<_, LayoutRow>(DELETE_MEMBER)
                    .bind(company_id)
                    .bind(user_id)
                    .persistent(false)
                    .fetch_optional(&mut *tx)
                    .await?
            }
            Scope::Company => {
                sqlx::query_as::<_, LayoutRow>(DELETE_COMPANY)
                    .bind(company_id)
                    .persistent(false)
                    .fetch_optional(&mut *tx)
                    .await?
            }
        };
        let Some(row) = row else {
            return Ok(None);
        };
        let removed = row.restore(company_id, scope)?;
        let action = audit(&removed);
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(Some(removed))
    }

    async fn purge(
        &self,
        target: PurgeTarget,
        inbox: &InboxEntry,
        audit: CountAudit,
    ) -> Result<Option<u64>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, inbox).await? {
            return Ok(None);
        }
        let deleted = match target {
            PurgeTarget::Member {
                company_id,
                user_id,
                up_to,
            } => sqlx::query(PURGE_MEMBER)
                .bind(company_id)
                .bind(user_id)
                .bind(up_to)
                .persistent(false)
                .execute(&mut *tx)
                .await?
                .rows_affected(),
            PurgeTarget::User(user_id) => sqlx::query(PURGE_USER)
                .bind(user_id)
                .persistent(false)
                .execute(&mut *tx)
                .await?
                .rows_affected(),
            PurgeTarget::Company(company_id) => {
                let members = sqlx::query(PURGE_COMPANY_MEMBERS)
                    .bind(company_id)
                    .persistent(false)
                    .execute(&mut *tx)
                    .await?
                    .rows_affected();
                let default = sqlx::query(PURGE_COMPANY_DEFAULT)
                    .bind(company_id)
                    .persistent(false)
                    .execute(&mut *tx)
                    .await?
                    .rows_affected();
                members + default
            }
        };
        let action = audit(deleted);
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(Some(deleted))
    }
}
