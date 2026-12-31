use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::fixation_repository::FixationRepository;
use crate::enterprise::entities::fixation::{Fixation, FixationRecord};

macro_rules! select_fixations {
    () => {
        "SELECT id, company_id, contract_id, quantity, price_per_sack, fixed_on, created_at
         FROM finance.fixations"
    };
}

#[derive(sqlx::FromRow)]
struct FixationRow {
    id: Uuid,
    company_id: Uuid,
    contract_id: Uuid,
    quantity: i64,
    price_per_sack: i64,
    fixed_on: NaiveDate,
    created_at: DateTime<Utc>,
}

impl FixationRow {
    fn into_fixation(self) -> Result<Fixation, RepositoryError> {
        Fixation::restore(FixationRecord {
            id: self.id,
            company_id: self.company_id,
            contract_id: self.contract_id,
            quantity: self.quantity,
            price_per_sack: self.price_per_sack,
            fixed_on: self.fixed_on,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgFixationRepository {
    pool: PgPool,
}

impl PgFixationRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl FixationRepository for PgFixationRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Fixation>, RepositoryError> {
        sqlx::query_as::<_, FixationRow>(concat!(
            select_fixations!(),
            " WHERE company_id = $1 AND id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(FixationRow::into_fixation)
        .transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Fixation>, RepositoryError> {
        sqlx::query_as::<_, FixationRow>(concat!(
            select_fixations!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(FixationRow::into_fixation)
        .collect()
    }

    async fn of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Fixation>, RepositoryError> {
        sqlx::query_as::<_, FixationRow>(concat!(
            select_fixations!(),
            " WHERE company_id = $1 AND contract_id = $2 ORDER BY fixed_on, created_at, id"
        ))
        .bind(company_id)
        .bind(contract_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(FixationRow::into_fixation)
        .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        contract_id: Option<Uuid>,
        page: &PageRequest,
    ) -> Result<Page<Fixation>, RepositoryError> {
        let items = sqlx::query_as::<_, FixationRow>(concat!(
            select_fixations!(),
            " WHERE company_id = $1 AND ($2::uuid IS NULL OR contract_id = $2)
              ORDER BY fixed_on DESC, created_at DESC, id DESC LIMIT $3 OFFSET $4"
        ))
        .bind(company_id)
        .bind(contract_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(FixationRow::into_fixation)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.fixations
             WHERE company_id = $1 AND ($2::uuid IS NULL OR contract_id = $2)",
        )
        .bind(company_id)
        .bind(contract_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn used(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, RepositoryError> {
        let rows: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT i.fixation_id, SUM(i.quantity)::bigint
             FROM finance.sale_items i
             JOIN finance.sales s ON s.id = i.sale_id
             WHERE s.company_id = $1 AND s.status <> 'canceled' AND i.fixation_id = ANY($2)
               AND (s.status <> 'reverted' OR EXISTS (
                 SELECT 1 FROM finance.sale_allocations a
                 WHERE a.id = i.allocation_id AND a.ended_at IS NULL AND a.quantity < s.quantity))
             GROUP BY i.fixation_id",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }
}
