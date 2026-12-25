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
            scales,
            tickets,
            participant_aliases,
            product_aliases,
            discount_aliases,
            write_idempotency,
        ): (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM weighing.scales WHERE company_id = $1 AND kind = 'scale'),
               (SELECT count(*) FROM weighing.tickets WHERE company_id = $1),
               (SELECT count(*) FROM weighing.participant_aliases WHERE company_id = $1),
               (SELECT count(*) FROM weighing.product_aliases WHERE company_id = $1),
               (SELECT count(*) FROM weighing.discount_aliases WHERE company_id = $1),
               (SELECT count(*) FROM weighing.write_idempotency WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(CompanyDataCounts {
            scales,
            tickets,
            participant_aliases,
            product_aliases,
            discount_aliases,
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
            "DELETE FROM weighing.tickets WHERE company_id = $1",
            "DELETE FROM weighing.participant_aliases WHERE company_id = $1",
            "DELETE FROM weighing.product_aliases WHERE company_id = $1",
            "DELETE FROM weighing.discount_aliases WHERE company_id = $1",
            "DELETE FROM weighing.scales WHERE company_id = $1",
            "DELETE FROM weighing.manual_ticket_counters WHERE company_id = $1",
            "DELETE FROM weighing.write_idempotency WHERE company_id = $1",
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
