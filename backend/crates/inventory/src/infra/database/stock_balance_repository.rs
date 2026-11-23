use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::{
    ProductStock, StockBalanceFilter, StockBalanceRepository, StockTotals,
};
use crate::enterprise::entities::StockBalance;
use crate::enterprise::value_objects::MeasurementUnit;

#[derive(FromRow)]
struct StockBalanceRow {
    company_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    value: i64,
    unit: String,
    category: String,
}

#[derive(FromRow)]
struct ProductStockRow {
    product_id: Uuid,
    product_name: String,
    total: i64,
    own: i64,
    partners: i64,
    partners_owing: i64,
}

#[derive(FromRow)]
struct StockTotalsRow {
    quantity: i64,
    value: i64,
    count: i64,
}

macro_rules! stock_balance_filter {
    () => {
        "
FROM inventory.stock_balances b
JOIN inventory.products p ON p.id = b.product_id
LEFT JOIN inventory.harvests h ON h.id = b.harvest_id
WHERE b.company_id = $1
  AND ($2::UUID IS NULL OR b.product_id = $2)
  AND ($3::UUID IS NULL OR b.owner_id = $3)
  AND ($4::UUID IS NULL OR b.harvest_id = $4)
  AND ($5::TEXT IS NULL OR p.category = $5)
  AND ($6::TEXT IS NULL OR p.subcategory = $6)
  AND (NOT $7::BOOLEAN OR b.owner_id IS NULL)
  AND ($8::BOOLEAN OR (b.quantity <> 0 AND p.deleted_at IS NULL AND h.deleted_at IS NULL))
  AND (NOT $9::BOOLEAN OR b.quantity < 0)"
    };
}

const LIST: &str = concat!(
    "SELECT b.company_id, b.product_id, b.owner_id, b.harvest_id, b.quantity, b.value, p.unit, p.category",
    stock_balance_filter!(),
    " ORDER BY b.product_id, b.owner_id NULLS FIRST, b.harvest_id NULLS FIRST LIMIT $10 OFFSET $11"
);

const COUNT: &str = concat!("SELECT count(*)", stock_balance_filter!());

const TOTALS: &str = concat!(
    "SELECT coalesce(sum(b.quantity), 0)::BIGINT AS quantity, coalesce(sum(b.value), 0)::BIGINT AS value, count(*) AS count",
    stock_balance_filter!()
);

const SUMMARY: &str = "
SELECT p.id AS product_id, p.name AS product_name,
       coalesce(sum(b.quantity), 0)::BIGINT AS total,
       coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NULL), 0)::BIGINT AS own,
       coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NOT NULL), 0)::BIGINT AS partners,
       coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NOT NULL AND b.quantity < 0), 0)::BIGINT AS partners_owing
FROM inventory.products p
LEFT JOIN inventory.stock_balances b ON b.company_id = p.company_id AND b.product_id = p.id
WHERE p.company_id = $1 AND p.category = 'grain' AND p.deleted_at IS NULL
GROUP BY p.id, p.name
ORDER BY p.name, p.id";

pub(crate) struct PgStockBalanceRepository {
    pool: PgPool,
}

impl PgStockBalanceRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl StockBalanceRepository for PgStockBalanceRepository {
    async fn list(
        &self,
        company_id: Uuid,
        filter: &StockBalanceFilter,
        page: &PageRequest,
    ) -> Result<Page<StockBalance>, RepositoryError> {
        let rows = sqlx::query_as::<_, StockBalanceRow>(LIST)
            .bind(company_id)
            .bind(filter.product_id)
            .bind(filter.owner_id)
            .bind(filter.harvest_id)
            .bind(filter.category.as_deref())
            .bind(filter.subcategory.as_deref())
            .bind(filter.own_stock)
            .bind(filter.include_hidden)
            .bind(filter.negative)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .bind(company_id)
            .bind(filter.product_id)
            .bind(filter.owner_id)
            .bind(filter.harvest_id)
            .bind(filter.category.as_deref())
            .bind(filter.subcategory.as_deref())
            .bind(filter.own_stock)
            .bind(filter.include_hidden)
            .bind(filter.negative)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(|r| {
                    Ok(StockBalance {
                        company_id: r.company_id,
                        product_id: r.product_id,
                        owner_id: r.owner_id,
                        harvest_id: r.harvest_id,
                        quantity: r.quantity,
                        value: r.value,
                        unit: MeasurementUnit::parse(&r.unit).map_err(corrupt)?,
                        grain: r.category == "grain",
                    })
                })
                .collect::<Result<_, RepositoryError>>()?,
            total,
        })
    }

    async fn totals(
        &self,
        company_id: Uuid,
        filter: &StockBalanceFilter,
    ) -> Result<StockTotals, RepositoryError> {
        let row = sqlx::query_as::<_, StockTotalsRow>(TOTALS)
            .bind(company_id)
            .bind(filter.product_id)
            .bind(filter.owner_id)
            .bind(filter.harvest_id)
            .bind(filter.category.as_deref())
            .bind(filter.subcategory.as_deref())
            .bind(filter.own_stock)
            .bind(filter.include_hidden)
            .bind(filter.negative)
            .persistent(false)
            .fetch_one(&self.pool)
            .await?;
        Ok(StockTotals {
            quantity: row.quantity,
            value: row.value,
            count: row.count,
        })
    }

    async fn summary(&self, company_id: Uuid) -> Result<Vec<ProductStock>, RepositoryError> {
        let rows = sqlx::query_as::<_, ProductStockRow>(SUMMARY)
            .bind(company_id)
            .persistent(false)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .into_iter()
            .map(|r| ProductStock {
                product_id: r.product_id,
                product_name: r.product_name,
                total: r.total,
                own: r.own,
                partners: r.partners,
                partners_owing: r.partners_owing,
            })
            .collect())
    }
}
