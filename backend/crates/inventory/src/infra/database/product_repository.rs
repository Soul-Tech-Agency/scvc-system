use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{Page, PageRequest, RepositoryError, UseCaseError, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::{ProductFilter, ProductRepository};
use crate::enterprise::entities::Product;
use crate::enterprise::value_objects::rules::{product_has_stock, product_in_use};
use crate::enterprise::value_objects::{MeasurementUnit, ProductCategory};

#[derive(FromRow)]
pub(crate) struct ProductRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    category: String,
    subcategory: Option<String>,
    unit: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl ProductRow {
    pub(crate) fn into_product(self) -> Result<Product, RepositoryError> {
        Product::restore(
            self.id,
            self.company_id,
            &self.name,
            ProductCategory::parse(&self.category, self.subcategory.as_deref()).map_err(corrupt)?,
            MeasurementUnit::parse(&self.unit).map_err(corrupt)?,
            self.created_at,
            self.deleted_at,
        )
        .map_err(corrupt)
    }
}

const FIND: &str = "
SELECT id, company_id, name, category, subcategory, unit, created_at, deleted_at
FROM inventory.products
WHERE company_id = $1 AND id = $2 AND ($3 OR deleted_at IS NULL)";

const EXISTS_NAME: &str = "
SELECT EXISTS (
  SELECT 1 FROM inventory.products
  WHERE company_id = $1 AND name = $2 AND deleted_at IS NULL AND ($3::UUID IS NULL OR id <> $3)
)";

macro_rules! product_filter {
    () => {
        "
FROM inventory.products
WHERE company_id = $1 AND deleted_at IS NULL
  AND ($2::TEXT IS NULL OR category = $2)
  AND ($3::TEXT IS NULL OR subcategory = $3)
  AND ($4::TEXT IS NULL OR strpos(normalized_name, $4) > 0)"
    };
}

const LIST: &str = concat!(
    "SELECT id, company_id, name, category, subcategory, unit, created_at, deleted_at",
    product_filter!(),
    " ORDER BY created_at DESC, id DESC LIMIT $5 OFFSET $6"
);

const COUNT: &str = concat!("SELECT count(*)", product_filter!());

const INSERT: &str = "
INSERT INTO inventory.products (id, company_id, name, normalized_name, category, subcategory, unit, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)";

const UPDATE: &str = "
UPDATE inventory.products SET name = $3, normalized_name = $4, deleted_at = $5
WHERE id = $1 AND company_id = $2";

const LOCK: &str = "SELECT id FROM inventory.products WHERE id = $1 AND company_id = $2 FOR UPDATE";

const HAS_STOCK: &str = "SELECT EXISTS (SELECT 1 FROM inventory.stock_balances WHERE company_id = $2 AND product_id = $1 AND quantity <> 0)";

const IN_USE: &str = "SELECT EXISTS (SELECT 1 FROM inventory.movement_lines WHERE company_id = $2 AND product_id = $1)";

const DELETE_BALANCES: &str =
    "DELETE FROM inventory.stock_balances WHERE company_id = $2 AND product_id = $1";

const DELETE: &str = "DELETE FROM inventory.products WHERE id = $1 AND company_id = $2";

pub(crate) struct PgProductRepository {
    pool: PgPool,
}

impl PgProductRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
        include_removed: bool,
    ) -> Result<Option<Product>, RepositoryError> {
        sqlx::query_as::<_, ProductRow>(FIND)
            .bind(company_id)
            .bind(id)
            .bind(include_removed)
            .fetch_optional(&self.pool)
            .await?
            .map(ProductRow::into_product)
            .transpose()
    }
}

#[async_trait]
impl ProductRepository for PgProductRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Product>, RepositoryError> {
        self.find(company_id, id, false).await
    }

    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Product>, RepositoryError> {
        self.find(company_id, id, true).await
    }

    async fn exists_name(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(EXISTS_NAME)
            .bind(company_id)
            .bind(name)
            .bind(except)
            .fetch_one(&self.pool)
            .await?)
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ProductFilter,
        page: &PageRequest,
    ) -> Result<Page<Product>, RepositoryError> {
        let rows = sqlx::query_as::<_, ProductRow>(LIST)
            .bind(company_id)
            .bind(filter.category.as_deref())
            .bind(filter.subcategory.as_deref())
            .bind(filter.search.as_deref())
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .bind(company_id)
            .bind(filter.category.as_deref())
            .bind(filter.subcategory.as_deref())
            .bind(filter.search.as_deref())
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(ProductRow::into_product)
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn register(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(INSERT)
            .bind(product.id())
            .bind(product.company_id())
            .bind(product.name())
            .bind(product.normalized_name())
            .bind(product.category().as_str())
            .bind(product.category().subcategory())
            .bind(product.unit().as_str())
            .bind(product.created_at())
            .bind(product.deleted_at())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        Ok(tx.commit().await?)
    }

    async fn update(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(UPDATE)
            .bind(product.id())
            .bind(product.company_id())
            .bind(product.name())
            .bind(product.normalized_name())
            .bind(product.deleted_at())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        Ok(tx.commit().await?)
    }

    async fn remove(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        sqlx::query(LOCK)
            .bind(product.id())
            .bind(product.company_id())
            .execute(&mut *tx)
            .await
            .map_err(RepositoryError::from)?;
        let has_stock: bool = sqlx::query_scalar(HAS_STOCK)
            .bind(product.id())
            .bind(product.company_id())
            .fetch_one(&mut *tx)
            .await
            .map_err(RepositoryError::from)?;
        if has_stock {
            return Err(product_has_stock().into());
        }
        sqlx::query(UPDATE)
            .bind(product.id())
            .bind(product.company_id())
            .bind(product.name())
            .bind(product.normalized_name())
            .bind(product.deleted_at())
            .execute(&mut *tx)
            .await
            .map_err(RepositoryError::from)?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(())
    }

    async fn purge(
        &self,
        product: &Product,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        sqlx::query(LOCK)
            .bind(product.id())
            .bind(product.company_id())
            .execute(&mut *tx)
            .await
            .map_err(RepositoryError::from)?;
        let in_use: bool = sqlx::query_scalar(IN_USE)
            .bind(product.id())
            .bind(product.company_id())
            .fetch_one(&mut *tx)
            .await
            .map_err(RepositoryError::from)?;
        if in_use {
            return Err(product_in_use().into());
        }
        sqlx::query(DELETE_BALANCES)
            .bind(product.id())
            .bind(product.company_id())
            .execute(&mut *tx)
            .await
            .map_err(RepositoryError::from)?;
        sqlx::query(DELETE)
            .bind(product.id())
            .bind(product.company_id())
            .execute(&mut *tx)
            .await
            .map_err(RepositoryError::from)?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(())
    }
}
