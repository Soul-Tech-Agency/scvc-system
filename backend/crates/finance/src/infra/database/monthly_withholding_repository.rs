use std::collections::HashSet;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::monthly_withholding_repository::MonthlyWithholdingRepository;
use crate::enterprise::entities::monthly_withholding::{
    MonthlyWithholding, MonthlyWithholdingRecord,
};

#[derive(sqlx::FromRow)]
pub(super) struct MonthRow {
    id: Uuid,
    company_id: Uuid,
    tax_id: Uuid,
    month: NaiveDate,
    payee_id: Uuid,
    due_on: NaiveDate,
}

impl MonthRow {
    pub(super) fn into_month(self) -> MonthlyWithholding {
        MonthlyWithholding::restore(MonthlyWithholdingRecord {
            id: self.id,
            company_id: self.company_id,
            tax_id: self.tax_id,
            month: self.month,
            payee_id: self.payee_id,
            due_on: self.due_on,
        })
    }
}

pub struct PgMonthlyWithholdingRepository {
    pool: PgPool,
}

impl PgMonthlyWithholdingRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl MonthlyWithholdingRepository for PgMonthlyWithholdingRepository {
    async fn find(
        &self,
        company_id: Uuid,
        tax_id: Uuid,
        month: NaiveDate,
    ) -> Result<Option<MonthlyWithholding>, RepositoryError> {
        Ok(sqlx::query_as::<_, MonthRow>(
            "SELECT id, company_id, tax_id, month, payee_id, due_on
             FROM finance.monthly_withholdings
             WHERE company_id = $1 AND tax_id = $2 AND month = $3",
        )
        .bind(company_id)
        .bind(tax_id)
        .bind(month)
        .fetch_optional(&self.pool)
        .await?
        .map(MonthRow::into_month))
    }

    async fn of_tax(
        &self,
        company_id: Uuid,
        tax_id: Uuid,
    ) -> Result<Vec<MonthlyWithholding>, RepositoryError> {
        Ok(sqlx::query_as::<_, MonthRow>(
            "SELECT id, company_id, tax_id, month, payee_id, due_on
             FROM finance.monthly_withholdings
             WHERE company_id = $1 AND tax_id = $2
             ORDER BY month, id",
        )
        .bind(company_id)
        .bind(tax_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(MonthRow::into_month)
        .collect())
    }

    async fn titles_ever_settled(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        if title_ids.is_empty() {
            return Ok(HashSet::new());
        }
        Ok(sqlx::query_scalar::<_, Uuid>(
            "SELECT DISTINCT s.title_id
             FROM finance.settlements s
             JOIN finance.titles t ON t.id = s.title_id AND t.company_id = $1
             LEFT JOIN finance.offsets o ON o.id = s.offset_id
             WHERE s.title_id = ANY($2) AND o.purpose IS DISTINCT FROM 'reversal'",
        )
        .bind(company_id)
        .bind(title_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .collect())
    }
}
