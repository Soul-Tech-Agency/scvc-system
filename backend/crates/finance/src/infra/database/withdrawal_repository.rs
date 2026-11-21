use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::{CommercialFilter, WithdrawalRepository};
use crate::enterprise::entities::{Withdrawal, WithdrawalCharge, WithdrawalDraft};
use crate::enterprise::value_objects::CommercialStatus;

#[derive(FromRow)]
struct WithdrawalRow {
    id: Uuid,
    company_id: Uuid,
    movement_id: Uuid,
    ticket_id: Option<Uuid>,
    producer_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    withdrawn_on: NaiveDate,
    harvest_id: Option<Uuid>,
    status: String,
    version: i64,
    created_at: DateTime<Utc>,
    fee_per_sack: Option<i64>,
    value: Option<i64>,
}

impl WithdrawalRow {
    fn into_withdrawal(self) -> Result<Withdrawal, RepositoryError> {
        let charge = match (self.fee_per_sack, self.value) {
            (Some(fee), Some(value)) => {
                Some(WithdrawalCharge::restore(fee, value).map_err(corrupt)?)
            }
            _ => None,
        };
        Withdrawal::restore(
            self.id,
            self.company_id,
            WithdrawalDraft {
                movement_id: self.movement_id,
                ticket_id: self.ticket_id,
                producer_id: self.producer_id,
                product_id: self.product_id,
                quantity: self.quantity,
                withdrawn_on: self.withdrawn_on,
                harvest_id: self.harvest_id,
            },
            charge,
            CommercialStatus::parse(&self.status).map_err(corrupt)?,
            self.version,
            self.created_at,
        )
        .map_err(corrupt)
    }
}

macro_rules! columns {
    () => {
        "SELECT w.id, w.company_id, w.movement_id, w.ticket_id, w.producer_id, w.product_id, w.quantity,
       w.withdrawn_on, w.harvest_id, w.status, w.version, w.created_at, c.fee_per_sack, c.value
FROM finance.withdrawals w
LEFT JOIN finance.withdrawal_charges c ON c.withdrawal_id = w.id"
    };
}

const FIND: &str = concat!(columns!(), " WHERE w.company_id = $1 AND w.id = $2");

const FIND_BY_MOVEMENT: &str = concat!(
    columns!(),
    " WHERE w.company_id = $1 AND w.movement_id = $2"
);

const PENDING: &str = concat!(
    columns!(),
    " WHERE w.company_id = $1 AND w.status = 'pending' ORDER BY w.withdrawn_on, w.id"
);

macro_rules! filter {
    () => {
        " WHERE w.company_id = $1
  AND ($2::UUID IS NULL OR w.producer_id = $2)
  AND ($3::UUID IS NULL OR w.product_id = $3)
  AND ($4::UUID IS NULL OR w.harvest_id = $4)
  AND ($5::TEXT IS NULL OR w.status = $5)
  AND ($6::DATE IS NULL OR w.withdrawn_on >= $6)
  AND ($7::DATE IS NULL OR w.withdrawn_on <= $7)"
    };
}

const LIST: &str = concat!(
    columns!(),
    filter!(),
    " ORDER BY w.withdrawn_on DESC, w.id DESC LIMIT $8 OFFSET $9"
);

const COUNT: &str = concat!("SELECT count(*) FROM finance.withdrawals w", filter!());

pub(crate) struct PgWithdrawalRepository {
    pool: PgPool,
}

impl PgWithdrawalRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn one(
        &self,
        sql: &'static str,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Withdrawal>, RepositoryError> {
        sqlx::query_as::<_, WithdrawalRow>(sql)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(WithdrawalRow::into_withdrawal)
            .transpose()
    }
}

#[async_trait]
impl WithdrawalRepository for PgWithdrawalRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Withdrawal>, RepositoryError> {
        self.one(FIND, company_id, id).await
    }

    async fn find_by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Withdrawal>, RepositoryError> {
        self.one(FIND_BY_MOVEMENT, company_id, movement_id).await
    }

    async fn pending(&self, company_id: Uuid) -> Result<Vec<Withdrawal>, RepositoryError> {
        sqlx::query_as::<_, WithdrawalRow>(PENDING)
            .persistent(false)
            .bind(company_id)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(WithdrawalRow::into_withdrawal)
            .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &CommercialFilter,
        page: &PageRequest,
    ) -> Result<Page<Withdrawal>, RepositoryError> {
        let status = filter.status.map(|s| s.as_str());
        let rows = sqlx::query_as::<_, WithdrawalRow>(LIST)
            .persistent(false)
            .bind(company_id)
            .bind(filter.partner_id)
            .bind(filter.product_id)
            .bind(filter.harvest_id)
            .bind(status)
            .bind(filter.from)
            .bind(filter.to)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .persistent(false)
            .bind(company_id)
            .bind(filter.partner_id)
            .bind(filter.product_id)
            .bind(filter.harvest_id)
            .bind(status)
            .bind(filter.from)
            .bind(filter.to)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(WithdrawalRow::into_withdrawal)
                .collect::<Result<_, _>>()?,
            total,
        })
    }
}
