use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::input_purchase_repository::{
    InputPurchaseFilter, InputPurchaseRepository,
};
use crate::enterprise::entities::input_purchase::{
    InputPurchase, InputPurchaseItem, InputPurchaseRecord,
};
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;

macro_rules! select_input_purchases {
    () => {
        "SELECT p.id, p.company_id, p.supplier_id, p.invoice_number, p.purchased_on,
                p.category_id, p.status, p.purchase_request_id, p.freight_value, p.freight_id,
                p.version, p.created_at
         FROM finance.input_purchases p"
    };
}

macro_rules! filter_input_purchases {
    () => {
        " WHERE p.company_id = $1
            AND ($2::uuid IS NULL OR p.supplier_id = $2)
            AND ($3::uuid IS NULL OR EXISTS (
              SELECT 1 FROM finance.input_purchase_items i
              WHERE i.input_purchase_id = p.id AND i.product_id = $3))
            AND ($4::text IS NULL OR p.status = $4)
            AND ($5::date IS NULL OR p.purchased_on >= $5)
            AND ($6::date IS NULL OR p.purchased_on <= $6)
            AND ($7::boolean IS NULL OR EXISTS (
              SELECT 1 FROM finance.barter_purchases b WHERE b.input_purchase_id = p.id) = $7)
            AND (($8::uuid IS NULL AND $9::uuid IS NULL)
              OR p.supplier_id = $8 OR p.category_id = $9)"
    };
}

#[derive(sqlx::FromRow)]
struct InputPurchaseRow {
    id: Uuid,
    company_id: Uuid,
    supplier_id: Uuid,
    invoice_number: Option<String>,
    purchased_on: NaiveDate,
    category_id: Uuid,
    status: String,
    purchase_request_id: Option<Uuid>,
    freight_value: Option<i64>,
    freight_id: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
}

async fn assemble(
    conn: &mut PgConnection,
    rows: Vec<InputPurchaseRow>,
) -> Result<Vec<InputPurchase>, RepositoryError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let mut items: HashMap<Uuid, Vec<InputPurchaseItem>> = HashMap::new();
    let item_rows: Vec<(Uuid, Uuid, i64, i64, Option<i64>)> = sqlx::query_as(
        "SELECT input_purchase_id, product_id, quantity, cost, package_grams
         FROM finance.input_purchase_items
         WHERE input_purchase_id = ANY($1) ORDER BY input_purchase_id, line",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    for (purchase_id, product_id, quantity, cost, package_grams) in item_rows {
        let item = InputPurchaseItem::new(product_id, quantity, cost).map_err(corrupt)?;
        items
            .entry(purchase_id)
            .or_default()
            .push(item.in_packages_of(package_grams));
    }
    rows.into_iter()
        .map(|row| {
            InputPurchase::restore(InputPurchaseRecord {
                id: row.id,
                company_id: row.company_id,
                supplier_id: row.supplier_id,
                invoice_number: row.invoice_number,
                purchased_on: row.purchased_on,
                category_id: row.category_id,
                items: items.remove(&row.id).unwrap_or_default(),
                status: row.status.parse::<InputPurchaseStatus>().map_err(corrupt)?,
                purchase_request_id: row.purchase_request_id,
                freight_value: row.freight_value,
                freight_id: row.freight_id,
                version: row.version,
                created_at: row.created_at,
            })
            .map_err(corrupt)
        })
        .collect()
}

pub struct PgInputPurchaseRepository {
    pool: PgPool,
}

impl PgInputPurchaseRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl InputPurchaseRepository for PgInputPurchaseRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<InputPurchase>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, InputPurchaseRow>(concat!(
            select_input_purchases!(),
            " WHERE p.company_id = $1 AND p.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
        Ok(assemble(&mut conn, rows).await?.into_iter().next())
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<InputPurchase>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, InputPurchaseRow>(concat!(
            select_input_purchases!(),
            " WHERE p.company_id = $1 AND p.id = ANY($2) ORDER BY p.id"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&mut *conn)
        .await?;
        assemble(&mut conn, rows).await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &InputPurchaseFilter,
        page: &PageRequest,
    ) -> Result<Page<InputPurchase>, RepositoryError> {
        let status = filter.status.map(|status| status.as_str());
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, InputPurchaseRow>(concat!(
            select_input_purchases!(),
            filter_input_purchases!(),
            " ORDER BY p.purchased_on DESC, p.created_at DESC, p.id DESC LIMIT $10 OFFSET $11"
        ))
        .bind(company_id)
        .bind(filter.supplier_id)
        .bind(filter.product_id)
        .bind(status)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.in_barter)
        .bind(filter.alike_supplier_id)
        .bind(filter.alike_category_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&mut *conn)
        .await?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM finance.input_purchases p",
            filter_input_purchases!()
        ))
        .bind(company_id)
        .bind(filter.supplier_id)
        .bind(filter.product_id)
        .bind(status)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.in_barter)
        .bind(filter.alike_supplier_id)
        .bind(filter.alike_category_id)
        .fetch_one(&mut *conn)
        .await?;
        let items = assemble(&mut conn, rows).await?;
        Ok(Page { items, total })
    }

    async fn has_freight(
        &self,
        company_id: Uuid,
        freight_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finance.input_purchases
             WHERE company_id = $1 AND freight_id = $2 AND status = 'registered')",
        )
        .bind(company_id)
        .bind(freight_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn has_undone_freight(
        &self,
        company_id: Uuid,
        freight_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finance.input_purchases
             WHERE company_id = $1 AND freight_id = $2 AND status <> 'registered')",
        )
        .bind(company_id)
        .bind(freight_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn barter_contracts(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT input_purchase_id, contract_id FROM finance.barter_purchases
             WHERE company_id = $1 AND input_purchase_id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }
}
