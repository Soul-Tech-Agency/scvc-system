use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::{BoardPriceFilter, BoardPriceRepository, Outcome, Refusal};
use crate::enterprise::entities::BoardPrice;

#[derive(FromRow)]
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
        BoardPrice::restore(
            self.id,
            self.company_id,
            self.product_id,
            self.effective_at,
            self.price_per_sack,
            self.created_at,
        )
        .map_err(corrupt)
    }
}

macro_rules! columns {
    () => {
        "SELECT b.id, b.company_id, b.product_id, b.effective_at, b.price_per_sack, b.created_at FROM finance.board_prices b"
    };
}

const FIND: &str = concat!(columns!(), " WHERE b.company_id = $1 AND b.id = $2");

const IN_EFFECT: &str = concat!(
    columns!(),
    " WHERE b.company_id = $1 AND b.product_id = $2 AND b.effective_at <= $3
ORDER BY b.effective_at DESC LIMIT 1"
);

macro_rules! filter {
    () => {
        " WHERE b.company_id = $1
  AND ($2::UUID IS NULL OR b.product_id = $2)
  AND ($3::TIMESTAMPTZ IS NULL OR b.effective_at >= $3)
  AND ($4::TIMESTAMPTZ IS NULL OR b.effective_at < $4)
  AND ($5::TIMESTAMPTZ IS NULL OR (b.effective_at <= $5 AND NOT EXISTS (
       SELECT 1 FROM finance.board_prices o
       WHERE o.company_id = b.company_id AND o.product_id = b.product_id
         AND o.effective_at > b.effective_at AND o.effective_at <= $5)))"
    };
}

const LIST: &str = concat!(
    columns!(),
    filter!(),
    " ORDER BY b.effective_at DESC, b.id DESC LIMIT $6 OFFSET $7"
);

const COUNT: &str = concat!("SELECT count(*) FROM finance.board_prices b", filter!());

const LOCK: &str =
    "SELECT id FROM finance.board_prices WHERE company_id = $1 AND id = $2 FOR UPDATE";

const IN_USE: &str = "
SELECT EXISTS (SELECT 1 FROM finance.purchase_spot_prices WHERE company_id = $1 AND board_price_id = $2)
    OR EXISTS (SELECT 1 FROM finance.purchase_items WHERE company_id = $1 AND board_price_id = $2)
    OR EXISTS (SELECT 1 FROM finance.sale_items WHERE company_id = $1 AND board_price_id = $2)";

const DELETE: &str = "DELETE FROM finance.board_prices WHERE company_id = $1 AND id = $2";

pub(crate) struct PgBoardPriceRepository {
    pool: PgPool,
}

impl PgBoardPriceRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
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
        sqlx::query_as::<_, BoardPriceRow>(FIND)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(BoardPriceRow::into_board_price)
            .transpose()
    }

    async fn in_effect(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<Option<BoardPrice>, RepositoryError> {
        sqlx::query_as::<_, BoardPriceRow>(IN_EFFECT)
            .bind(company_id)
            .bind(product_id)
            .bind(at)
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
        let rows = sqlx::query_as::<_, BoardPriceRow>(LIST)
            .persistent(false)
            .bind(company_id)
            .bind(filter.product_id)
            .bind(filter.from)
            .bind(filter.to)
            .bind(filter.in_effect_at)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .persistent(false)
            .bind(company_id)
            .bind(filter.product_id)
            .bind(filter.from)
            .bind(filter.to)
            .bind(filter.in_effect_at)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(BoardPriceRow::into_board_price)
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn remove(
        &self,
        board_price: &BoardPrice,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let locked: Option<Uuid> = sqlx::query_scalar(LOCK)
            .bind(board_price.company_id())
            .bind(board_price.id())
            .fetch_optional(&mut *tx)
            .await?;
        if locked.is_none() {
            return Ok(Outcome::Refused(Refusal::BoardPriceNotFound));
        }
        let in_use: bool = sqlx::query_scalar(IN_USE)
            .bind(board_price.company_id())
            .bind(board_price.id())
            .fetch_one(&mut *tx)
            .await?;
        if in_use {
            return Ok(Outcome::Refused(Refusal::BoardPriceInUse));
        }
        sqlx::query(DELETE)
            .bind(board_price.company_id())
            .bind(board_price.id())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }
}
