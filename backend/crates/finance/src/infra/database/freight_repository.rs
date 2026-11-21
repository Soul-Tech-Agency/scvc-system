use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::{FreightFilter, FreightRepository};
use crate::enterprise::entities::{Freight, FreightDraft, FreightPayment};
use crate::enterprise::value_objects::{FreightMethod, FreightTerms};

#[derive(FromRow)]
struct FreightRow {
    id: Uuid,
    company_id: Uuid,
    ticket_id: Option<Uuid>,
    carrier_id: Uuid,
    terms: String,
    company_pays: bool,
    informed_value: Option<i64>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    method: Option<String>,
    rate: Option<i64>,
    measure: Option<Decimal>,
    value: Option<i64>,
    due_on: Option<NaiveDate>,
}

impl FreightRow {
    fn into_freight(self) -> Result<Freight, RepositoryError> {
        let payment = match (self.method, self.rate, self.value, self.due_on) {
            (Some(method), Some(rate), Some(value), Some(due_on)) => Some(
                FreightPayment::restore(
                    FreightMethod::parse(&method).map_err(corrupt)?,
                    rate,
                    self.measure,
                    value,
                    due_on,
                )
                .map_err(corrupt)?,
            ),
            _ => None,
        };
        Freight::restore(
            self.id,
            self.company_id,
            FreightDraft {
                ticket_id: self.ticket_id,
                carrier_id: self.carrier_id,
                terms: FreightTerms::parse(&self.terms).map_err(corrupt)?,
                company_pays: self.company_pays,
                payment,
                informed_value: self.informed_value,
            },
            self.version,
            self.created_at,
            self.deleted_at,
        )
        .map_err(corrupt)
    }
}

macro_rules! columns {
    () => {
        "SELECT f.id, f.company_id, f.ticket_id, f.carrier_id, f.terms, f.company_pays, f.informed_value,
       f.version, f.created_at, f.deleted_at, p.method, p.rate, p.measure, p.value, p.due_on
FROM finance.freights f
LEFT JOIN finance.freight_payments p ON p.freight_id = f.id"
    };
}

const FIND: &str = concat!(
    columns!(),
    " WHERE f.company_id = $1 AND f.id = $2 AND f.deleted_at IS NULL"
);

macro_rules! filter {
    () => {
        " WHERE f.company_id = $1 AND f.deleted_at IS NULL
  AND ($2::UUID IS NULL OR f.ticket_id = $2)
  AND ($3::UUID IS NULL OR f.carrier_id = $3)
  AND ($4::BOOLEAN IS NULL OR f.company_pays = $4)
  AND ($5::TIMESTAMPTZ IS NULL OR f.created_at >= $5)
  AND ($6::TIMESTAMPTZ IS NULL OR f.created_at < $6)"
    };
}

const LIST: &str = concat!(
    columns!(),
    filter!(),
    " ORDER BY f.created_at DESC, f.id DESC LIMIT $7 OFFSET $8"
);

const COUNT: &str = concat!("SELECT count(*) FROM finance.freights f", filter!());

pub(crate) struct PgFreightRepository {
    pool: PgPool,
}

impl PgFreightRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl FreightRepository for PgFreightRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Freight>, RepositoryError> {
        sqlx::query_as::<_, FreightRow>(FIND)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(FreightRow::into_freight)
            .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &FreightFilter,
        page: &PageRequest,
    ) -> Result<Page<Freight>, RepositoryError> {
        let rows = sqlx::query_as::<_, FreightRow>(LIST)
            .persistent(false)
            .bind(company_id)
            .bind(filter.ticket_id)
            .bind(filter.carrier_id)
            .bind(filter.company_pays)
            .bind(filter.from)
            .bind(filter.to)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .persistent(false)
            .bind(company_id)
            .bind(filter.ticket_id)
            .bind(filter.carrier_id)
            .bind(filter.company_pays)
            .bind(filter.from)
            .bind(filter.to)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(FreightRow::into_freight)
                .collect::<Result<_, _>>()?,
            total,
        })
    }
}
