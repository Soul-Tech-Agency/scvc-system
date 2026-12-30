use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::board_price_repository::{
    BoardPriceFilter, BoardPriceRepository,
};
use crate::enterprise::entities::board_price::{BoardPrice, BoardPriceRecord};

macro_rules! select_board_prices {
    () => {
        "SELECT b.id, b.company_id, b.product_id, b.effective_at, b.price_per_sack, b.created_at
         FROM finance.board_prices b"
    };
}

macro_rules! filter_board_prices {
    () => {
        " WHERE b.company_id = $1
            AND ($2::uuid IS NULL OR b.product_id = $2)
            AND ($3::timestamptz IS NULL OR b.effective_at >= $3)
            AND ($4::timestamptz IS NULL OR b.effective_at <= $4)
            AND ($5::timestamptz IS NULL OR b.id IN (
              SELECT DISTINCT ON (product_id) id FROM finance.board_prices
              WHERE company_id = $1 AND effective_at <= $5
              ORDER BY product_id, effective_at DESC, id DESC))
            AND ($6::timestamptz IS NULL
              OR b.effective_at BETWEEN $6 AND $7
              OR b.id IN (
                SELECT DISTINCT ON (product_id) id FROM finance.board_prices
                WHERE company_id = $1 AND effective_at <= $6
                ORDER BY product_id, effective_at DESC, id DESC))"
    };
}

#[derive(sqlx::FromRow)]
struct BoardPriceRow {
    id: Uuid,
    company_id: Uuid,
    product_id: Uuid,
    effective_at: DateTime<Utc>,
    price_per_sack: i64,
    created_at: DateTime<Utc>,
}

impl BoardPriceRow {
    fn into_board_price(self) -> Result<BoardPrice, RepositoryError> {
        BoardPrice::restore(BoardPriceRecord {
            id: self.id,
            company_id: self.company_id,
            product_id: self.product_id,
            effective_at: self.effective_at,
            price_per_sack: self.price_per_sack,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgBoardPriceRepository {
    pool: PgPool,
}

impl PgBoardPriceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl BoardPriceRepository for PgBoardPriceRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<BoardPrice>, RepositoryError> {
        sqlx::query_as::<_, BoardPriceRow>(concat!(
            select_board_prices!(),
            " WHERE b.company_id = $1 AND b.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(BoardPriceRow::into_board_price)
        .transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<BoardPrice>, RepositoryError> {
        sqlx::query_as::<_, BoardPriceRow>(concat!(
            select_board_prices!(),
            " WHERE b.company_id = $1 AND b.id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(BoardPriceRow::into_board_price)
        .collect()
    }

    async fn in_effect_at(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        moment: DateTime<Utc>,
    ) -> Result<Option<BoardPrice>, RepositoryError> {
        sqlx::query_as::<_, BoardPriceRow>(concat!(
            select_board_prices!(),
            " WHERE b.company_id = $1 AND b.product_id = $2 AND b.effective_at <= $3
              ORDER BY b.effective_at DESC, b.id DESC LIMIT 1"
        ))
        .bind(company_id)
        .bind(product_id)
        .bind(moment)
        .fetch_optional(&self.pool)
        .await?
        .map(BoardPriceRow::into_board_price)
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &BoardPriceFilter,
        page: &PageRequest,
    ) -> Result<Page<BoardPrice>, RepositoryError> {
        let (day_start, day_end) = match filter.in_effect_on {
            Some(day) => (Some(day.starts_at), Some(day.ends_at)),
            None => (None, None),
        };
        let items = sqlx::query_as::<_, BoardPriceRow>(concat!(
            select_board_prices!(),
            filter_board_prices!(),
            " ORDER BY b.effective_at DESC, b.id DESC LIMIT $8 OFFSET $9"
        ))
        .bind(company_id)
        .bind(filter.product_id)
        .bind(filter.from)
        .bind(filter.to)
        .bind(filter.in_effect_at)
        .bind(day_start)
        .bind(day_end)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(BoardPriceRow::into_board_price)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM finance.board_prices b",
            filter_board_prices!()
        ))
        .bind(company_id)
        .bind(filter.product_id)
        .bind(filter.from)
        .bind(filter.to)
        .bind(filter.in_effect_at)
        .bind(day_start)
        .bind(day_end)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn exists_at(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        effective_at: DateTime<Utc>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.board_prices
               WHERE company_id = $1 AND product_id = $2 AND effective_at = $3)",
        )
        .bind(company_id)
        .bind(product_id)
        .bind(effective_at)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn in_use(&self, _company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finance.purchase_spot_prices WHERE board_price_id = $1)
                 OR EXISTS (SELECT 1 FROM finance.purchase_items WHERE board_price_id = $1)
                 OR EXISTS (SELECT 1 FROM finance.sale_items WHERE board_price_id = $1)
                 OR EXISTS (SELECT 1 FROM finance.purchase_lousa_references WHERE board_price_id = $1)",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }
}
