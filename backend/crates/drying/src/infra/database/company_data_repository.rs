use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::INBOX;
use crate::application::repositories::traits::{CompanyDataCounts, CompanyDataRepository};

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
        let (cost_items, dryers, silos, shifts, readings): (i64, i64, i64, i64, i64) =
            sqlx::query_as(
                "SELECT
                   (SELECT count(*) FROM drying.cost_items WHERE company_id = $1),
                   (SELECT count(*) FROM drying.dryers WHERE company_id = $1),
                   (SELECT count(*) FROM drying.silos WHERE company_id = $1),
                   (SELECT count(*) FROM drying.shifts WHERE company_id = $1),
                   (SELECT count(*) FROM drying.readings r
                      JOIN drying.shifts s ON s.id = r.shift_id
                    WHERE s.company_id = $1)",
            )
            .bind(company_id)
            .fetch_one(&self.pool)
            .await?;
        Ok(CompanyDataCounts {
            cost_items,
            dryers,
            silos,
            shifts,
            readings,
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
            "DELETE FROM drying.shifts WHERE company_id = $1",
            "DELETE FROM drying.dryers WHERE company_id = $1",
            "DELETE FROM drying.silos WHERE company_id = $1",
            "DELETE FROM drying.cost_items WHERE company_id = $1",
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
