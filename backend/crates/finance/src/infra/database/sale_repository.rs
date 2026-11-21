use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::{CommercialFilter, SaleRepository};
use crate::enterprise::entities::{Sale, SaleDraft, SaleItem};
use crate::enterprise::value_objects::{CommercialStatus, SaleSource};

#[derive(FromRow)]
struct SaleRow {
    id: Uuid,
    company_id: Uuid,
    movement_id: Uuid,
    source: String,
    ticket_id: Option<Uuid>,
    buyer_id: Option<Uuid>,
    product_id: Uuid,
    quantity: i64,
    sold_on: NaiveDate,
    occurred_at: DateTime<Utc>,
    harvest_id: Option<Uuid>,
    price_per_sack: Option<i64>,
    contract_id: Option<Uuid>,
    status: String,
    version: i64,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct ItemRow {
    sale_id: Uuid,
    quantity: i64,
    price_per_sack: Option<i64>,
    fixation_id: Option<Uuid>,
    board_price_id: Option<Uuid>,
    value: Option<i64>,
}

macro_rules! columns {
    () => {
        "SELECT id, company_id, movement_id, source, ticket_id, buyer_id, product_id, quantity, sold_on,
       occurred_at, harvest_id, price_per_sack, contract_id, status, version, created_at
FROM finance.sales"
    };
}

const FIND: &str = concat!(columns!(), " WHERE company_id = $1 AND id = $2");

const FIND_BY_MOVEMENT: &str = concat!(columns!(), " WHERE company_id = $1 AND movement_id = $2");

const WAITING: &str = concat!(
    columns!(),
    " WHERE company_id = $1 AND product_id = $2 AND occurred_at >= $3
  AND status = 'pending' AND source = 'transfer' AND price_per_sack IS NULL AND contract_id IS NULL
ORDER BY occurred_at, id"
);

macro_rules! filter {
    () => {
        " WHERE company_id = $1
  AND ($2::UUID IS NULL OR buyer_id = $2)
  AND ($3::UUID IS NULL OR product_id = $3)
  AND ($4::UUID IS NULL OR harvest_id = $4)
  AND ($5::TEXT IS NULL OR status = $5)
  AND ($6::DATE IS NULL OR sold_on >= $6)
  AND ($7::DATE IS NULL OR sold_on <= $7)"
    };
}

const LIST: &str = concat!(
    columns!(),
    filter!(),
    " ORDER BY sold_on DESC, id DESC LIMIT $8 OFFSET $9"
);

const COUNT: &str = concat!("SELECT count(*) FROM finance.sales", filter!());

const ITEMS: &str = "
SELECT sale_id, quantity, price_per_sack, fixation_id, board_price_id, value
FROM finance.sale_items WHERE sale_id = ANY($1) ORDER BY sale_id, line";

pub(crate) struct PgSaleRepository {
    pool: PgPool,
}

impl PgSaleRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn restore(&self, rows: Vec<SaleRow>) -> Result<Vec<Sale>, RepositoryError> {
        let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
        let mut items: HashMap<Uuid, Vec<SaleItem>> = HashMap::new();
        for row in sqlx::query_as::<_, ItemRow>(ITEMS)
            .persistent(false)
            .bind(&ids)
            .fetch_all(&self.pool)
            .await?
        {
            items.entry(row.sale_id).or_default().push(SaleItem {
                quantity: row.quantity,
                price_per_sack: row.price_per_sack,
                fixation_id: row.fixation_id,
                board_price_id: row.board_price_id,
                value: row.value,
            });
        }
        rows.into_iter()
            .map(|row| {
                Sale::restore(
                    row.id,
                    row.company_id,
                    SaleDraft {
                        movement_id: row.movement_id,
                        source: SaleSource::parse(&row.source).map_err(corrupt)?,
                        ticket_id: row.ticket_id,
                        buyer_id: row.buyer_id,
                        product_id: row.product_id,
                        quantity: row.quantity,
                        occurred_at: row.occurred_at,
                        harvest_id: row.harvest_id,
                    },
                    row.sold_on,
                    row.price_per_sack,
                    row.contract_id,
                    items.remove(&row.id).unwrap_or_default(),
                    CommercialStatus::parse(&row.status).map_err(corrupt)?,
                    row.version,
                    row.created_at,
                )
                .map_err(corrupt)
            })
            .collect()
    }

    async fn one(
        &self,
        sql: &'static str,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Sale>, RepositoryError> {
        let rows = sqlx::query_as::<_, SaleRow>(sql)
            .bind(company_id)
            .bind(id)
            .fetch_all(&self.pool)
            .await?;
        Ok(self.restore(rows).await?.pop())
    }
}

#[async_trait]
impl SaleRepository for PgSaleRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Sale>, RepositoryError> {
        self.one(FIND, company_id, id).await
    }

    async fn find_by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Sale>, RepositoryError> {
        self.one(FIND_BY_MOVEMENT, company_id, movement_id).await
    }

    async fn waiting_for_board(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<Sale>, RepositoryError> {
        let rows = sqlx::query_as::<_, SaleRow>(WAITING)
            .persistent(false)
            .bind(company_id)
            .bind(product_id)
            .bind(since)
            .fetch_all(&self.pool)
            .await?;
        self.restore(rows).await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &CommercialFilter,
        page: &PageRequest,
    ) -> Result<Page<Sale>, RepositoryError> {
        let status = filter.status.map(|s| s.as_str());
        let rows = sqlx::query_as::<_, SaleRow>(LIST)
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
            items: self.restore(rows).await?,
            total,
        })
    }
}
