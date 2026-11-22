use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::{InputPurchaseFilter, InputPurchaseRepository};
use crate::enterprise::entities::{InputPurchase, InputPurchaseDraft, InputPurchaseItem};
use crate::enterprise::value_objects::InputPurchaseStatus;

#[derive(FromRow)]
struct InputPurchaseRow {
    id: Uuid,
    company_id: Uuid,
    supplier_id: Uuid,
    invoice_number: Option<String>,
    purchased_on: NaiveDate,
    category_id: Uuid,
    status: String,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct ItemRow {
    input_purchase_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    cost: i64,
}

macro_rules! columns {
    () => {
        "SELECT p.id, p.company_id, p.supplier_id, p.invoice_number, p.purchased_on, p.category_id, p.status, p.created_at
FROM finance.input_purchases p"
    };
}

const FIND: &str = concat!(columns!(), " WHERE p.company_id = $1 AND p.id = $2");

macro_rules! filter {
    () => {
        " WHERE p.company_id = $1
  AND ($2::UUID IS NULL OR p.supplier_id = $2)
  AND ($3::UUID IS NULL OR EXISTS (
       SELECT 1 FROM finance.input_purchase_items i WHERE i.input_purchase_id = p.id AND i.product_id = $3))
  AND ($4::TEXT IS NULL OR p.status = $4)
  AND ($5::DATE IS NULL OR p.purchased_on >= $5)
  AND ($6::DATE IS NULL OR p.purchased_on <= $6)"
    };
}

const LIST: &str = concat!(
    columns!(),
    filter!(),
    " ORDER BY p.purchased_on DESC, p.id DESC LIMIT $7 OFFSET $8"
);

const COUNT: &str = concat!("SELECT count(*) FROM finance.input_purchases p", filter!());

const ITEMS: &str = "
SELECT input_purchase_id, product_id, quantity, cost
FROM finance.input_purchase_items WHERE input_purchase_id = ANY($1) ORDER BY input_purchase_id, line";

pub(crate) struct PgInputPurchaseRepository {
    pool: PgPool,
}

impl PgInputPurchaseRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn restore(
        &self,
        rows: Vec<InputPurchaseRow>,
    ) -> Result<Vec<InputPurchase>, RepositoryError> {
        let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
        let mut items: HashMap<Uuid, Vec<InputPurchaseItem>> = HashMap::new();
        for row in sqlx::query_as::<_, ItemRow>(ITEMS)
            .persistent(false)
            .bind(&ids)
            .fetch_all(&self.pool)
            .await?
        {
            items.entry(row.input_purchase_id).or_default().push(
                InputPurchaseItem::new(row.product_id, row.quantity, row.cost).map_err(corrupt)?,
            );
        }
        rows.into_iter()
            .map(|row| {
                InputPurchase::restore(
                    row.id,
                    row.company_id,
                    InputPurchaseDraft {
                        supplier_id: row.supplier_id,
                        invoice_number: row.invoice_number,
                        purchased_on: row.purchased_on,
                        category_id: row.category_id,
                        items: items.remove(&row.id).unwrap_or_default(),
                    },
                    InputPurchaseStatus::parse(&row.status).map_err(corrupt)?,
                    row.created_at,
                )
                .map_err(corrupt)
            })
            .collect()
    }
}

#[async_trait]
impl InputPurchaseRepository for PgInputPurchaseRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<InputPurchase>, RepositoryError> {
        let rows = sqlx::query_as::<_, InputPurchaseRow>(FIND)
            .bind(company_id)
            .bind(id)
            .fetch_all(&self.pool)
            .await?;
        Ok(self.restore(rows).await?.pop())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &InputPurchaseFilter,
        page: &PageRequest,
    ) -> Result<Page<InputPurchase>, RepositoryError> {
        let status = filter.status.map(|s| s.as_str());
        let rows = sqlx::query_as::<_, InputPurchaseRow>(LIST)
            .persistent(false)
            .bind(company_id)
            .bind(filter.supplier_id)
            .bind(filter.product_id)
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
            .bind(filter.supplier_id)
            .bind(filter.product_id)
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
