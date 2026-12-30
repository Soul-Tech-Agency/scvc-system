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
        let (
            properties,
            fields,
            machines,
            plantings,
            applications,
            harvest_records,
            write_idempotency,
        ): (
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM farming.properties WHERE company_id = $1),
               (SELECT count(*) FROM farming.fields WHERE company_id = $1),
               (SELECT count(*) FROM farming.machines WHERE company_id = $1),
               (SELECT count(*) FROM farming.plantings WHERE company_id = $1),
               (SELECT count(*) FROM farming.applications WHERE company_id = $1),
               (SELECT count(*) FROM farming.harvest_records WHERE company_id = $1),
               (SELECT count(*) FROM farming.write_idempotency WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(CompanyDataCounts {
            properties,
            fields,
            machines,
            plantings,
            applications,
            harvest_records,
            write_idempotency,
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
            "DELETE FROM farming.harvest_records WHERE company_id = $1",
            "DELETE FROM farming.application_items WHERE application_id IN (
               SELECT id FROM farming.applications WHERE company_id = $1
             )",
            "DELETE FROM farming.applications WHERE company_id = $1",
            "DELETE FROM farming.plantings WHERE company_id = $1",
            "DELETE FROM farming.fields WHERE company_id = $1",
            "DELETE FROM farming.properties WHERE company_id = $1",
            "DELETE FROM farming.machines WHERE company_id = $1",
            "DELETE FROM farming.write_idempotency WHERE company_id = $1",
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
