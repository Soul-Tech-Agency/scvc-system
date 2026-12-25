use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::PgPool;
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
        let (areas, sectors, tasks, observations, attachments, steps): (
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM tasks.areas WHERE company_id = $1),
               (SELECT count(*) FROM tasks.sectors WHERE company_id = $1),
               (SELECT count(*) FROM tasks.tasks WHERE company_id = $1),
               (SELECT count(*) FROM tasks.observations WHERE company_id = $1),
               (SELECT count(*) FROM tasks.attachments WHERE company_id = $1),
               (SELECT count(*) FROM tasks.task_steps WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(CompanyDataCounts {
            areas,
            sectors,
            tasks,
            observations,
            attachments,
            steps,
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
            "DELETE FROM tasks.tasks WHERE company_id = $1",
            "DELETE FROM tasks.task_sequences WHERE company_id = $1",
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
