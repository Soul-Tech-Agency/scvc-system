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
        #[allow(clippy::type_complexity)]
        let (
            employees,
            time_punches,
            time_punch_adjustments,
            time_sheet_closings,
            employee_salaries,
            salary_launches,
        ): (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM staff.employees WHERE company_id = $1),
               (SELECT count(*) FROM staff.time_punches WHERE company_id = $1),
               (SELECT count(*) FROM staff.time_punch_adjustments WHERE company_id = $1),
               (SELECT count(*) FROM staff.time_sheet_closings WHERE company_id = $1),
               (SELECT count(*) FROM staff.employee_salaries WHERE company_id = $1),
               (SELECT count(*) FROM staff.salary_launches WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(CompanyDataCounts {
            employees,
            time_punches,
            time_punch_adjustments,
            time_sheet_closings,
            employee_salaries,
            salary_launches,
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
            "DELETE FROM staff.time_punch_adjustments WHERE company_id = $1",
            "DELETE FROM staff.time_punches WHERE company_id = $1",
            "DELETE FROM staff.time_sheet_closings WHERE company_id = $1",
            "DELETE FROM staff.salary_launches WHERE company_id = $1",
            "DELETE FROM staff.employee_salaries WHERE company_id = $1",
            "DELETE FROM staff.employees WHERE company_id = $1",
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

    async fn count_partner_employees(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT count(*) FROM staff.employees WHERE company_id = $1 AND partner_id = $2",
        )
        .bind(company_id)
        .bind(partner_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn clear_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        // The terms go (nothing more is launched); the ledger stays as history, as
        // finance keeps the titles (ADR 0015, Decision 6).
        sqlx::query(
            "DELETE FROM staff.employee_salaries s
             USING staff.employees e
             WHERE s.employee_id = e.id AND s.company_id = e.company_id
               AND e.company_id = $1 AND e.partner_id = $2",
        )
        .bind(company_id)
        .bind(partner_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE staff.employees SET job_title = '', notes = NULL
             WHERE company_id = $1 AND partner_id = $2",
        )
        .bind(company_id)
        .bind(partner_id)
        .execute(&mut *tx)
        .await?;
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
