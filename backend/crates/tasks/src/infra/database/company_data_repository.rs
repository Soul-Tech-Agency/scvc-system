use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::{PgPool, Row};
use uuid::Uuid;

use super::INBOX;
use crate::application::repositories::traits::company_data_repository::{
    CompanyDataCounts, CompanyDataRepository,
};

pub struct PgCompanyDataRepository {
    pool: PgPool,
}

impl PgCompanyDataRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataRepository for PgCompanyDataRepository {
    async fn count(&self, company_id: Uuid) -> Result<CompanyDataCounts, RepositoryError> {
        let counts = sqlx::query(
            "SELECT
               (SELECT count(*) FROM tasks.areas WHERE company_id = $1) AS areas,
               (SELECT count(*) FROM tasks.sectors WHERE company_id = $1) AS sectors,
               (SELECT count(*) FROM tasks.tasks WHERE company_id = $1) AS tasks,
               (SELECT count(*) FROM tasks.observations WHERE company_id = $1) AS observations,
               (SELECT count(*) FROM tasks.attachments WHERE company_id = $1) AS attachments,
               (SELECT count(*) FROM tasks.task_steps WHERE company_id = $1) AS steps,
               (SELECT count(*) FROM tasks.task_comments WHERE company_id = $1) AS comments,
               (SELECT count(*) FROM tasks.task_events WHERE company_id = $1) AS task_events,
               (SELECT count(*) FROM tasks.task_files WHERE company_id = $1) AS files,
               (SELECT count(*) FROM tasks.routines WHERE company_id = $1) AS routines,
               (SELECT count(*) FROM tasks.routine_runs WHERE company_id = $1) AS routine_runs,
               (SELECT count(*) FROM tasks.write_idempotency WHERE company_id = $1)
                 AS write_idempotency",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(CompanyDataCounts {
            areas: counts.try_get("areas")?,
            sectors: counts.try_get("sectors")?,
            tasks: counts.try_get("tasks")?,
            observations: counts.try_get("observations")?,
            attachments: counts.try_get("attachments")?,
            steps: counts.try_get("steps")?,
            comments: counts.try_get("comments")?,
            task_events: counts.try_get("task_events")?,
            files: counts.try_get("files")?,
            routines: counts.try_get("routines")?,
            routine_runs: counts.try_get("routine_runs")?,
            write_idempotency: counts.try_get("write_idempotency")?,
        })
    }

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        for statement in [
            "DELETE FROM tasks.attachments WHERE company_id = $1",
            "DELETE FROM tasks.observations WHERE company_id = $1",
            "DELETE FROM tasks.task_steps WHERE company_id = $1",
            "DELETE FROM tasks.task_comments WHERE company_id = $1",
            "DELETE FROM tasks.task_events WHERE company_id = $1",
            "DELETE FROM tasks.task_files WHERE company_id = $1",
            "DELETE FROM tasks.write_idempotency WHERE company_id = $1",
            "DELETE FROM tasks.tasks WHERE company_id = $1",
            "DELETE FROM tasks.task_sequences WHERE company_id = $1",
            "DELETE FROM tasks.routine_runs WHERE company_id = $1",
            "DELETE FROM tasks.routines WHERE company_id = $1",
            "DELETE FROM tasks.sectors WHERE company_id = $1",
            "DELETE FROM tasks.areas WHERE company_id = $1",
        ] {
            sqlx::query(statement)
                .bind(company_id)
                .execute(&mut *tx)
                .await?;
        }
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
