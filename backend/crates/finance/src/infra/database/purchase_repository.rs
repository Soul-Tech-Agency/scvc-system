use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::{CommercialFilter, PurchaseRepository};
use crate::enterprise::entities::{Purchase, PurchaseDraft, PurchaseItem, SpotPrice};
use crate::enterprise::value_objects::CommercialStatus;

#[derive(FromRow)]
struct PurchaseRow {
    id: Uuid,
    company_id: Uuid,
    producer_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    purchased_on: NaiveDate,
    harvest_id: Option<Uuid>,
    contract_id: Option<Uuid>,
    status: String,
    rejection_code: Option<String>,
    version: i64,
    created_at: DateTime<Utc>,
    board_price_id: Option<Uuid>,
    board_price: Option<i64>,
    premium: Option<i64>,
}

#[derive(FromRow)]
struct ItemRow {
    purchase_id: Uuid,
    quantity: i64,
    price_per_sack: Option<i64>,
    board_price_id: Option<Uuid>,
    value: Option<i64>,
}

macro_rules! columns {
    () => {
        "SELECT p.id, p.company_id, p.producer_id, p.product_id, p.quantity, p.purchased_on, p.harvest_id,
       p.contract_id, p.status, p.rejection_code, p.version, p.created_at, s.board_price_id, s.board_price, s.premium
FROM finance.purchases p
LEFT JOIN finance.purchase_spot_prices s ON s.purchase_id = p.id"
    };
}

const FIND: &str = concat!(columns!(), " WHERE p.company_id = $1 AND p.id = $2");

macro_rules! filter {
    () => {
        " WHERE p.company_id = $1
  AND ($2::UUID IS NULL OR p.producer_id = $2)
  AND ($3::UUID IS NULL OR p.product_id = $3)
  AND ($4::UUID IS NULL OR p.harvest_id = $4)
  AND ($5::TEXT IS NULL OR p.status = $5)
  AND ($6::DATE IS NULL OR p.purchased_on >= $6)
  AND ($7::DATE IS NULL OR p.purchased_on <= $7)"
    };
}

const LIST: &str = concat!(
    columns!(),
    filter!(),
    " ORDER BY p.purchased_on DESC, p.id DESC LIMIT $8 OFFSET $9"
);

const COUNT: &str = concat!("SELECT count(*) FROM finance.purchases p", filter!());

const ITEMS: &str = "
SELECT purchase_id, quantity, price_per_sack, board_price_id, value
FROM finance.purchase_items WHERE purchase_id = ANY($1) ORDER BY purchase_id, line";

pub(crate) struct PgPurchaseRepository {
    pool: PgPool,
}

impl PgPurchaseRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn restore(&self, rows: Vec<PurchaseRow>) -> Result<Vec<Purchase>, RepositoryError> {
        let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
        let mut items: HashMap<Uuid, Vec<PurchaseItem>> = HashMap::new();
        for row in sqlx::query_as::<_, ItemRow>(ITEMS)
            .persistent(false)
            .bind(&ids)
            .fetch_all(&self.pool)
            .await?
        {
            items
                .entry(row.purchase_id)
                .or_default()
                .push(PurchaseItem {
                    quantity: row.quantity,
                    price_per_sack: row.price_per_sack,
                    board_price_id: row.board_price_id,
                    value: row.value,
                });
        }
        rows.into_iter()
            .map(|row| {
                let spot_price = match (row.board_price_id, row.board_price, row.premium) {
                    (Some(id), Some(price), Some(premium)) => {
                        Some(SpotPrice::new(id, price, premium).map_err(corrupt)?)
                    }
                    _ => None,
                };
                Purchase::restore(
                    row.id,
                    row.company_id,
                    PurchaseDraft {
                        producer_id: row.producer_id,
                        product_id: row.product_id,
                        quantity: row.quantity,
                        purchased_on: row.purchased_on,
                        harvest_id: row.harvest_id,
                    },
                    spot_price,
                    row.contract_id,
                    items.remove(&row.id).unwrap_or_default(),
                    CommercialStatus::parse(&row.status).map_err(corrupt)?,
                    row.rejection_code,
                    row.version,
                    row.created_at,
                )
                .map_err(corrupt)
            })
            .collect()
    }
}

#[async_trait]
impl PurchaseRepository for PgPurchaseRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Purchase>, RepositoryError> {
        let rows = sqlx::query_as::<_, PurchaseRow>(FIND)
            .bind(company_id)
            .bind(id)
            .fetch_all(&self.pool)
            .await?;
        Ok(self.restore(rows).await?.pop())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &CommercialFilter,
        page: &PageRequest,
    ) -> Result<Page<Purchase>, RepositoryError> {
        let status = filter.status.map(|s| s.as_str());
        let rows = sqlx::query_as::<_, PurchaseRow>(LIST)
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
