use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::freight_repository::{
    FreightFilter, FreightRepository,
};
use crate::enterprise::entities::freight::{Freight, FreightPayment, FreightRecord};
use crate::enterprise::value_objects::freight_method::FreightMethod;
use crate::enterprise::value_objects::freight_terms::FreightTerms;

macro_rules! select_freights {
    () => {
        "SELECT f.id, f.company_id, f.ticket_id, f.carrier_id, f.terms, f.company_pays,
                f.informed_value, f.version, f.created_at, f.deleted_at,
                p.method, p.rate, p.measure, p.value AS payment_value, p.due_on
         FROM finance.freights f
         LEFT JOIN finance.freight_payments p ON p.freight_id = f.id"
    };
}

macro_rules! filter_freights {
    () => {
        " WHERE f.company_id = $1 AND f.deleted_at IS NULL
            AND ($2::uuid IS NULL OR f.ticket_id = $2)
            AND ($3::uuid IS NULL OR f.carrier_id = $3)
            AND ($4::boolean IS NULL OR f.company_pays = $4)
            AND ($5::date IS NULL OR (f.created_at AT TIME ZONE 'America/Sao_Paulo')::date >= $5)
            AND ($6::date IS NULL OR (f.created_at AT TIME ZONE 'America/Sao_Paulo')::date <= $6)"
    };
}

#[derive(sqlx::FromRow)]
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
    payment_value: Option<i64>,
    due_on: Option<NaiveDate>,
}

impl FreightRow {
    fn into_freight(self) -> Result<Freight, RepositoryError> {
        let payment = match (self.method, self.rate, self.payment_value, self.due_on) {
            (Some(method), Some(rate), Some(value), Some(due_on)) => {
                let payment = FreightPayment::new(
                    method.parse::<FreightMethod>().map_err(corrupt)?,
                    rate,
                    self.measure,
                    due_on,
                )
                .map_err(corrupt)?;
                if payment.value() != value {
                    return Err(RepositoryError::Unexpected(
                        "the stored freight value differs from its rate and measure".into(),
                    ));
                }
                Some(payment)
            }
            _ => None,
        };
        Freight::restore(FreightRecord {
            id: self.id,
            company_id: self.company_id,
            ticket_id: self.ticket_id,
            carrier_id: self.carrier_id,
            terms: self.terms.parse::<FreightTerms>().map_err(corrupt)?,
            company_pays: self.company_pays,
            payment,
            informed_value: self.informed_value,
            version: self.version,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgFreightRepository {
    pool: PgPool,
}

impl PgFreightRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl FreightRepository for PgFreightRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Freight>, RepositoryError> {
        sqlx::query_as::<_, FreightRow>(concat!(
            select_freights!(),
            " WHERE f.company_id = $1 AND f.id = $2 AND f.deleted_at IS NULL"
        ))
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
        let items = sqlx::query_as::<_, FreightRow>(concat!(
            select_freights!(),
            filter_freights!(),
            " ORDER BY f.created_at DESC, f.id DESC LIMIT $7 OFFSET $8"
        ))
        .bind(company_id)
        .bind(filter.ticket_id)
        .bind(filter.carrier_id)
        .bind(filter.company_pays)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(FreightRow::into_freight)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM finance.freights f",
            filter_freights!()
        ))
        .bind(company_id)
        .bind(filter.ticket_id)
        .bind(filter.carrier_id)
        .bind(filter.company_pays)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }
}
