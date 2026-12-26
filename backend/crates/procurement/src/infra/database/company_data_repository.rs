use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::INBOX;
use crate::application::repositories::traits::company_data_repository::{
    CompanyDataRepository, CompanyProcurementCounts,
};

const PURGE_ORDER: [&str; 11] = [
    "DELETE FROM procurement.write_idempotency WHERE company_id = $1",
    "DELETE FROM procurement.request_marks WHERE request_id IN
       (SELECT id FROM procurement.purchase_requests WHERE company_id = $1)",
    "DELETE FROM procurement.request_choices WHERE request_id IN
       (SELECT id FROM procurement.purchase_requests WHERE company_id = $1)",
    "DELETE FROM procurement.request_approvals WHERE request_id IN
       (SELECT id FROM procurement.purchase_requests WHERE company_id = $1)",
    "DELETE FROM procurement.request_buys WHERE request_id IN
       (SELECT id FROM procurement.purchase_requests WHERE company_id = $1)",
    "DELETE FROM procurement.request_cancellations WHERE request_id IN
       (SELECT id FROM procurement.purchase_requests WHERE company_id = $1)",
    "DELETE FROM procurement.request_expenses WHERE request_id IN
       (SELECT id FROM procurement.purchase_requests WHERE company_id = $1)",
    "DELETE FROM procurement.quote_files WHERE company_id = $1",
    "DELETE FROM procurement.quotes WHERE company_id = $1",
    "DELETE FROM procurement.purchase_requests WHERE company_id = $1",
    "DELETE FROM procurement.settings WHERE company_id = $1",
];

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
    async fn count(&self, company_id: Uuid) -> Result<CompanyProcurementCounts, RepositoryError> {
        let (purchase_requests, quotes, quote_files, request_marks, settings): (
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = sqlx::query_as(
            "SELECT
               (SELECT COUNT(*) FROM procurement.purchase_requests WHERE company_id = $1),
               (SELECT COUNT(*) FROM procurement.quotes WHERE company_id = $1),
               (SELECT COUNT(*) FROM procurement.quote_files WHERE company_id = $1),
               (SELECT COUNT(*) FROM procurement.request_marks m
                JOIN procurement.purchase_requests r ON r.id = m.request_id
                WHERE r.company_id = $1),
               (SELECT COUNT(*) FROM procurement.settings WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(CompanyProcurementCounts {
            purchase_requests,
            quotes,
            quote_files,
            request_marks,
            settings,
        })
    }

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox_entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, inbox_entry).await? {
            return Ok(false);
        }
        for statement in PURGE_ORDER {
            sqlx::query(statement)
                .bind(company_id)
                .execute(&mut *tx)
                .await?;
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn receive(&self, inbox_entry: &InboxEntry) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let recorded = inbox::record(&mut tx, INBOX, inbox_entry).await?;
        tx.commit().await?;
        Ok(recorded)
    }
}
