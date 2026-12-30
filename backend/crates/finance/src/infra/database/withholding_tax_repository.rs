use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::withholding_tax_repository::{
    ProducerTax, WithholdingTaxFilter, WithholdingTaxRepository,
};
use crate::enterprise::entities::withholding_notice::WithholdingNotice;
use crate::enterprise::entities::withholding_tax::{WithholdingTax, WithholdingTaxRecord};
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;

macro_rules! select_taxes {
    () => {
        "SELECT t.id, t.company_id, t.name, t.rate, t.withheld_by_default, t.active, t.payee_id,
                t.due_day, t.created_at, t.deleted_at, t.due_day_adjustment
         FROM finance.withholding_taxes t"
    };
}

#[derive(sqlx::FromRow)]
struct TaxRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    rate: i32,
    withheld_by_default: bool,
    active: bool,
    payee_id: Uuid,
    due_day: i16,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    due_day_adjustment: String,
}

impl TaxRow {
    fn into_tax(self) -> Result<WithholdingTax, RepositoryError> {
        WithholdingTax::restore(WithholdingTaxRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            rate: WithholdingRate::new(self.rate).map_err(corrupt)?,
            withheld_by_default: self.withheld_by_default,
            active: self.active,
            payee_id: self.payee_id,
            due_day: self.due_day,
            due_day_adjustment: self.due_day_adjustment.parse().map_err(corrupt)?,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

#[derive(sqlx::FromRow)]
struct ProducerTaxRow {
    #[sqlx(flatten)]
    tax: TaxRow,
    setting: Option<bool>,
}

pub(super) async fn lock_tax(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<WithholdingTax>, RepositoryError> {
    sqlx::query_as::<_, TaxRow>(concat!(
        select_taxes!(),
        " WHERE t.company_id = $1 AND t.id = $2 FOR UPDATE"
    ))
    .bind(company_id)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    .map(TaxRow::into_tax)
    .transpose()
}

pub struct PgWithholdingTaxRepository {
    pool: PgPool,
}

impl PgWithholdingTaxRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl WithholdingTaxRepository for PgWithholdingTaxRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<WithholdingTax>, RepositoryError> {
        sqlx::query_as::<_, TaxRow>(concat!(
            select_taxes!(),
            " WHERE t.company_id = $1 AND t.id = $2 AND t.deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(TaxRow::into_tax)
        .transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<WithholdingTax>, RepositoryError> {
        sqlx::query_as::<_, TaxRow>(concat!(
            select_taxes!(),
            " WHERE t.company_id = $1 AND t.id = ANY($2) ORDER BY t.name, t.id"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TaxRow::into_tax)
        .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &WithholdingTaxFilter,
        page: &PageRequest,
    ) -> Result<Page<WithholdingTax>, RepositoryError> {
        let items = sqlx::query_as::<_, TaxRow>(concat!(
            select_taxes!(),
            " WHERE t.company_id = $1 AND t.deleted_at IS NULL
                AND ($2::boolean IS NULL OR t.active = $2)
              ORDER BY t.name, t.id LIMIT $3 OFFSET $4"
        ))
        .bind(company_id)
        .bind(filter.active)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TaxRow::into_tax)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.withholding_taxes
             WHERE company_id = $1 AND deleted_at IS NULL AND ($2::boolean IS NULL OR active = $2)",
        )
        .bind(company_id)
        .bind(filter.active)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.withholding_taxes
               WHERE company_id = $1 AND name = $2 AND deleted_at IS NULL
                 AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(company_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.purchase_withholdings w
               JOIN finance.purchases p ON p.id = w.purchase_id
               WHERE p.company_id = $1 AND w.tax_id = $2)",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn of_producer(
        &self,
        company_id: Uuid,
        producer_id: Uuid,
    ) -> Result<Vec<ProducerTax>, RepositoryError> {
        sqlx::query_as::<_, ProducerTaxRow>(
            "SELECT t.id, t.company_id, t.name, t.rate, t.withheld_by_default, t.active,
                    t.payee_id, t.due_day, t.created_at, t.deleted_at, t.due_day_adjustment,
                    s.withheld AS setting
             FROM finance.withholding_taxes t
             LEFT JOIN finance.producer_withholdings s
               ON s.tax_id = t.id AND s.company_id = t.company_id AND s.producer_id = $2
             WHERE t.company_id = $1 AND t.deleted_at IS NULL
             ORDER BY t.name, t.id",
        )
        .bind(company_id)
        .bind(producer_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            Ok(ProducerTax {
                tax: row.tax.into_tax()?,
                setting: row.setting,
            })
        })
        .collect()
    }

    async fn notices(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
        only_moves: bool,
    ) -> Result<Vec<WithholdingNotice>, RepositoryError> {
        super::withholding_notices::notices_since(&self.pool, company_id, since, only_moves).await
    }
}
