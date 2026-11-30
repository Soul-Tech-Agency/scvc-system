use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::purchase_withholding_repository::{
    PurchaseWithholdingFilter, PurchaseWithholdingRepository, WithheldEntry, WithheldPage,
    WithheldTotal,
};
use crate::enterprise::value_objects::installment_status::InstallmentStatus;
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

macro_rules! withheld_from {
    () => {
        " FROM finance.purchase_withholdings w
          JOIN finance.purchases p ON p.id = w.purchase_id
          CROSS JOIN LATERAL (
            SELECT COALESCE(p.competence, date_trunc('month', p.purchased_on::timestamp)::date)
                     AS month
          ) c
          JOIN finance.purchase_items i ON i.purchase_id = p.id AND i.line = 1"
    };
}

macro_rules! withheld_where {
    () => {
        " WHERE p.company_id = $1 AND w.amount IS NOT NULL AND i.value IS NOT NULL
            AND w.status IN ('withheld', 'reverted')
            AND ($2::date IS NULL OR (CASE WHEN $7 THEN c.month ELSE p.purchased_on END)
                 >= (CASE WHEN $7 THEN date_trunc('month', $2::timestamp)::date ELSE $2 END))
            AND ($3::date IS NULL OR (CASE WHEN $7 THEN c.month ELSE p.purchased_on END) <= $3)
            AND ($4::uuid IS NULL OR w.tax_id = $4)
            AND ($5::uuid IS NULL OR p.producer_id = $5)
            AND ($6::text IS NULL OR w.status = $6)"
    };
}

#[derive(sqlx::FromRow)]
struct EntryRow {
    purchase_id: Uuid,
    purchased_on: NaiveDate,
    producer_id: Uuid,
    product_id: Uuid,
    gross_value: i64,
    tax_id: Uuid,
    tax_name: String,
    rate: i32,
    amount: i64,
    status: String,
    title_id: Option<Uuid>,
    title_amount: Option<i64>,
    title_settled: Option<i64>,
    competence: NaiveDate,
    competence_source: String,
    competence_pending: Option<NaiveDate>,
    competence_pending_reason: Option<String>,
    due_on: Option<NaiveDate>,
}

impl EntryRow {
    fn into_entry(self) -> Result<WithheldEntry, RepositoryError> {
        let title_status = match (self.title_amount, self.title_settled) {
            (Some(_), Some(0)) => Some(InstallmentStatus::Open),
            (Some(amount), Some(settled)) if settled >= amount => Some(InstallmentStatus::Settled),
            (Some(_), Some(_)) => Some(InstallmentStatus::Partial),
            _ => None,
        };
        Ok(WithheldEntry {
            purchase_id: self.purchase_id,
            purchased_on: self.purchased_on,
            producer_id: self.producer_id,
            product_id: self.product_id,
            gross_value: self.gross_value,
            tax_id: self.tax_id,
            tax_name: self.tax_name,
            rate: WithholdingRate::new(self.rate).map_err(corrupt)?,
            amount: self.amount,
            status: self.status.parse::<WithholdingStatus>().map_err(corrupt)?,
            title_id: self.title_id,
            title_status,
            competence: self.competence,
            competence_source: self.competence_source.parse().map_err(corrupt)?,
            competence_pending: self.competence_pending,
            competence_pending_reason: self
                .competence_pending_reason
                .as_deref()
                .map(str::parse)
                .transpose()
                .map_err(corrupt)?,
            due_on: self.due_on,
        })
    }
}

#[derive(sqlx::FromRow)]
struct TotalRow {
    tax_id: Uuid,
    name: String,
    amount: i64,
    reverted: i64,
}

pub struct PgPurchaseWithholdingRepository {
    pool: PgPool,
}

impl PgPurchaseWithholdingRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PurchaseWithholdingRepository for PgPurchaseWithholdingRepository {
    async fn list(
        &self,
        company_id: Uuid,
        filter: &PurchaseWithholdingFilter,
        page: &PageRequest,
    ) -> Result<WithheldPage, RepositoryError> {
        let status = filter.status.map(|status| status.as_str());
        let items = sqlx::query_as::<_, EntryRow>(concat!(
            "SELECT p.id AS purchase_id, p.purchased_on, p.producer_id, p.product_id,
                    i.value AS gross_value, w.tax_id, w.name AS tax_name, w.rate, w.amount,
                    w.status, t.id AS title_id, s.amount AS title_amount,
                    s.settled AS title_settled, c.month AS competence,
                    COALESCE(p.competence_source, 'purchased_on') AS competence_source,
                    p.competence_pending, p.competence_pending_reason, s.due_on",
            withheld_from!(),
            " LEFT JOIN finance.monthly_withholdings m
                ON m.company_id = p.company_id AND m.tax_id = w.tax_id
               AND m.month = c.month
              LEFT JOIN finance.titles t
                ON t.origin = 'monthly_withholding' AND t.origin_id = m.id
               AND t.deleted_at IS NULL
              LEFT JOIN LATERAL (
                SELECT SUM(n.amount)::bigint AS amount, SUM(n.settled)::bigint AS settled,
                       COALESCE(MIN(n.due_on) FILTER (WHERE n.settled < n.amount),
                                (array_agg(n.due_on ORDER BY n.number DESC))[1]) AS due_on
                FROM finance.installments n WHERE n.title_id = t.id
              ) s ON t.id IS NOT NULL",
            withheld_where!(),
            " ORDER BY p.purchased_on DESC, p.created_at DESC, p.id DESC, w.name, w.tax_id
              LIMIT $8 OFFSET $9"
        ))
        .bind(company_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.tax_id)
        .bind(filter.producer_id)
        .bind(status)
        .bind(filter.by_competence)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(EntryRow::into_entry)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*)",
            withheld_from!(),
            withheld_where!()
        ))
        .bind(company_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.tax_id)
        .bind(filter.producer_id)
        .bind(status)
        .bind(filter.by_competence)
        .fetch_one(&self.pool)
        .await?;
        let totals = sqlx::query_as::<_, TotalRow>(concat!(
            "SELECT w.tax_id, x.name, SUM(w.amount)::bigint AS amount,
                    COALESCE(SUM(w.amount) FILTER (WHERE w.status = 'reverted'), 0)::bigint
                      AS reverted",
            withheld_from!(),
            " JOIN finance.withholding_taxes x ON x.id = w.tax_id",
            withheld_where!(),
            " GROUP BY w.tax_id, x.name ORDER BY x.name, w.tax_id"
        ))
        .bind(company_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.tax_id)
        .bind(filter.producer_id)
        .bind(status)
        .bind(filter.by_competence)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| WithheldTotal {
            tax_id: row.tax_id,
            name: row.name,
            amount: row.amount,
            reverted: row.reverted,
        })
        .collect();
        Ok(WithheldPage {
            items,
            total,
            totals,
        })
    }
}
