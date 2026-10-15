use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::settlement_repository::{
    SettlementFilter, SettlementRepository,
};
use crate::enterprise::entities::settlement::{Settlement, SettlementRecord};

macro_rules! select_settlements {
    () => {
        "SELECT id, company_id, title_id, installment_number, account_id, amount, interest,
                discount, settled_on, created_at, deleted_at
         FROM finance.settlements"
    };
}

macro_rules! filter_settlements {
    () => {
        " WHERE company_id = $1 AND deleted_at IS NULL
            AND ($2::uuid IS NULL OR title_id = $2)
            AND ($3::uuid IS NULL OR account_id = $3)
            AND ($4::date IS NULL OR settled_on >= $4)
            AND ($5::date IS NULL OR settled_on <= $5)"
    };
}

#[derive(sqlx::FromRow)]
struct SettlementRow {
    id: Uuid,
    company_id: Uuid,
    title_id: Uuid,
    installment_number: i16,
    account_id: Uuid,
    amount: i64,
    interest: i64,
    discount: i64,
    settled_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl SettlementRow {
    fn into_settlement(self) -> Result<Settlement, RepositoryError> {
        Settlement::restore(SettlementRecord {
            id: self.id,
            company_id: self.company_id,
            title_id: self.title_id,
            installment_number: self.installment_number,
            account_id: self.account_id,
            amount: self.amount,
            interest: self.interest,
            discount: self.discount,
            settled_on: self.settled_on,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgSettlementRepository {
    pool: PgPool,
}

impl PgSettlementRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SettlementRepository for PgSettlementRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Settlement>, RepositoryError> {
        sqlx::query_as::<_, SettlementRow>(concat!(
            select_settlements!(),
            " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(SettlementRow::into_settlement)
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &SettlementFilter,
        page: &PageRequest,
    ) -> Result<Page<Settlement>, RepositoryError> {
        let items = sqlx::query_as::<_, SettlementRow>(concat!(
            select_settlements!(),
            filter_settlements!(),
            " ORDER BY settled_on DESC, created_at DESC, id DESC LIMIT $6 OFFSET $7"
        ))
        .bind(company_id)
        .bind(filter.title_id)
        .bind(filter.account_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(SettlementRow::into_settlement)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM finance.settlements",
            filter_settlements!()
        ))
        .bind(company_id)
        .bind(filter.title_id)
        .bind(filter.account_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError> {
        sqlx::query_as::<_, SettlementRow>(concat!(
            select_settlements!(),
            " WHERE company_id = $1 AND title_id = $2 AND deleted_at IS NULL
              ORDER BY settled_on, created_at, id"
        ))
        .bind(company_id)
        .bind(title_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(SettlementRow::into_settlement)
        .collect()
    }
}
