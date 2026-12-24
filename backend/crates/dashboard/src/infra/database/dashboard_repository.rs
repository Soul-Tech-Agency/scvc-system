use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::INBOX;
use crate::application::layout_state::{every_field, layout_state, personal_fields};
use crate::application::repositories::traits::dashboard_repository::{
    DashboardRepository, EndedDashboard, PurgeScope,
};
use crate::enterprise::entities::dashboard::Dashboard;
use crate::infra::layout_json::stored_layout;

const LAYOUT_SCHEMA: i16 = 1;

pub struct PgDashboardRepository {
    pool: PgPool,
}

impl PgDashboardRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn conflict() -> RepositoryError {
    RepositoryError::Conflict("dashboard version".to_string())
}

#[async_trait]
impl DashboardRepository for PgDashboardRepository {
    async fn find(
        &self,
        company_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Dashboard>, RepositoryError> {
        let row: Option<(Uuid, i32, serde_json::Value)> = sqlx::query_as(
            "SELECT id, version, layout FROM dashboard.dashboards
             WHERE company_id = $1 AND user_id = $2",
        )
        .bind(company_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|(id, version, layout)| {
            let layout = stored_layout(layout).map_err(|_| {
                RepositoryError::Unexpected(
                    format!("the stored layout of dashboard {id} is not readable").into(),
                )
            })?;
            Ok(Dashboard::restore(id, company_id, user_id, version, layout))
        })
        .transpose()
    }

    async fn insert(
        &self,
        dashboard: &Dashboard,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query(
            "INSERT INTO dashboard.dashboards
               (id, company_id, user_id, version, layout_schema, layout, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, now(), now())
             ON CONFLICT (company_id, user_id) DO NOTHING",
        )
        .bind(dashboard.id())
        .bind(dashboard.company_id())
        .bind(dashboard.user_id())
        .bind(dashboard.version())
        .bind(LAYOUT_SCHEMA)
        .bind(layout_state(dashboard.layout()))
        .execute(&mut *tx)
        .await?;
        if inserted.rows_affected() == 0 {
            return Err(conflict());
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn update(
        &self,
        dashboard: &Dashboard,
        read_version: i32,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE dashboard.dashboards
             SET version = $4, layout_schema = $5, layout = $6, updated_at = now()
             WHERE company_id = $1 AND user_id = $2 AND id = $7 AND version = $3",
        )
        .bind(dashboard.company_id())
        .bind(dashboard.user_id())
        .bind(read_version)
        .bind(dashboard.version())
        .bind(LAYOUT_SCHEMA)
        .bind(layout_state(dashboard.layout()))
        .bind(dashboard.id())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(conflict());
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn find_created_until(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        created_until: DateTime<Utc>,
    ) -> Result<Option<EndedDashboard>, RepositoryError> {
        let row: Option<(Uuid, i32, serde_json::Value)> = sqlx::query_as(
            "SELECT id, version, layout FROM dashboard.dashboards
             WHERE company_id = $1 AND user_id = $2 AND created_at <= $3",
        )
        .bind(company_id)
        .bind(user_id)
        .bind(created_until)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(id, version, layout)| EndedDashboard {
            id,
            company_id,
            user_id,
            version,
            personal_fields: stored_layout(layout.clone())
                .map_or_else(|_| every_field(&layout), |read| personal_fields(&read)),
            layout,
        }))
    }

    async fn delete(
        &self,
        dashboard: &EndedDashboard,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        let deleted = sqlx::query(
            "DELETE FROM dashboard.dashboards
             WHERE company_id = $1 AND user_id = $2 AND id = $3 AND version = $4",
        )
        .bind(dashboard.company_id)
        .bind(dashboard.user_id)
        .bind(dashboard.id)
        .bind(dashboard.version)
        .execute(&mut *tx)
        .await?;
        if deleted.rows_affected() == 0 {
            return Err(conflict());
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn count(&self, scope: PurgeScope) -> Result<i64, RepositoryError> {
        let (statement, id) = match scope {
            PurgeScope::User(id) => (
                "SELECT count(*) FROM dashboard.dashboards WHERE user_id = $1",
                id,
            ),
            PurgeScope::Company(id) => (
                "SELECT count(*) FROM dashboard.dashboards WHERE company_id = $1",
                id,
            ),
        };
        Ok(sqlx::query_scalar(statement)
            .bind(id)
            .fetch_one(&self.pool)
            .await?)
    }

    async fn purge(
        &self,
        scope: PurgeScope,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        let (statement, id) = match scope {
            PurgeScope::User(id) => ("DELETE FROM dashboard.dashboards WHERE user_id = $1", id),
            PurgeScope::Company(id) => {
                ("DELETE FROM dashboard.dashboards WHERE company_id = $1", id)
            }
        };
        sqlx::query(statement).bind(id).execute(&mut *tx).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }
}
