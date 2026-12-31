use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::brokerage_repository::BrokerageRepository;
use crate::enterprise::entities::brokerage::{Brokerage, BrokerageRecord};
use crate::enterprise::value_objects::broker_leftover::BrokerLeftover;
use crate::enterprise::value_objects::commission_rate::{CommissionRate, CommissionRateKind};

macro_rules! select_brokerages {
    () => {
        "SELECT id, company_id, contract_id, broker_id, rate_kind, rate_value, due_on, ended_at,
                created_at, on_net, leftover
         FROM finance.brokerages"
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct BrokerageRow {
    id: Uuid,
    company_id: Uuid,
    contract_id: Uuid,
    broker_id: Uuid,
    rate_kind: String,
    rate_value: i64,
    due_on: Option<NaiveDate>,
    ended_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    on_net: bool,
    leftover: Option<String>,
}

pub(super) fn rate_of(kind: &str, value: i64) -> Result<CommissionRate, RepositoryError> {
    CommissionRate::new(kind.parse::<CommissionRateKind>().map_err(corrupt)?, value)
        .map_err(corrupt)
}

impl BrokerageRow {
    fn into_brokerage(self) -> Result<Brokerage, RepositoryError> {
        Ok(Brokerage::restore(BrokerageRecord {
            id: self.id,
            company_id: self.company_id,
            contract_id: self.contract_id,
            broker_id: self.broker_id,
            rate: rate_of(&self.rate_kind, self.rate_value)?,
            due_on: self.due_on,
            ended_at: self.ended_at,
            created_at: self.created_at,
            on_net: self.on_net,
            leftover: self
                .leftover
                .map(|leftover| leftover.parse::<BrokerLeftover>().map_err(corrupt))
                .transpose()?,
        }))
    }
}

pub struct PgBrokerageRepository {
    pool: PgPool,
}

impl PgBrokerageRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl BrokerageRepository for PgBrokerageRepository {
    async fn current_of(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<Brokerage>, RepositoryError> {
        sqlx::query_as::<_, BrokerageRow>(concat!(
            select_brokerages!(),
            " WHERE company_id = $1 AND contract_id = ANY($2) AND ended_at IS NULL"
        ))
        .bind(company_id)
        .bind(contract_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(BrokerageRow::into_brokerage)
        .collect()
    }

    async fn of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Brokerage>, RepositoryError> {
        sqlx::query_as::<_, BrokerageRow>(concat!(
            select_brokerages!(),
            " WHERE company_id = $1 AND contract_id = $2 ORDER BY created_at, id"
        ))
        .bind(company_id)
        .bind(contract_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(BrokerageRow::into_brokerage)
        .collect()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Brokerage>, RepositoryError> {
        sqlx::query_as::<_, BrokerageRow>(concat!(
            select_brokerages!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(BrokerageRow::into_brokerage)
        .collect()
    }
}
