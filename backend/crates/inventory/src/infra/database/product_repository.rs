use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use super::{corrupt, refuse_conflict};
use crate::application::repositories::{Outcome, ProductFilter, ProductRepository, Refusal};
use crate::enterprise::entities::Product;
use crate::enterprise::value_objects::{
    MeasurementUnit, ProductCategory, name_key, normalize_name,
};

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

const SIMILAR_NAMES: &str = "
SELECT name FROM inventory.products
WHERE company_id = $1 AND normalized_name = $2 AND deleted_at IS NULL AND ($3::UUID IS NULL OR id <> $3)";

const LOCK_NAME: &str = "SELECT pg_advisory_xact_lock(hashtextextended('inventory.product_name:' || $1::TEXT || ':' || $2, 0))";

const STORED_NAME: &str =
    "SELECT name FROM inventory.products WHERE id = $1 AND company_id = $2 FOR UPDATE";

macro_rules! product_filter {
    () => {
        "
FROM inventory.products
WHERE company_id = $1
  AND ($5::UUID[] IS NULL OR id = ANY($5))
  AND (deleted_at IS NULL OR $5::UUID[] IS NOT NULL)
  AND ($2::TEXT IS NULL OR category = $2)
  AND ($3::TEXT IS NULL OR subcategory = $3)
  AND ($4::TEXT IS NULL OR strpos(normalized_name, $4) > 0)"
    };
}

const LIST: &str = concat!(
    "SELECT id, company_id, name, category, subcategory, unit, created_at, deleted_at",
    product_filter!(),
    " ORDER BY created_at DESC, id DESC LIMIT $6 OFFSET $7"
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

async fn name_taken(
    conn: &mut PgConnection,
    company_id: Uuid,
    name: &str,
    except: Option<Uuid>,
) -> Result<bool, RepositoryError> {
    let key = name_key(name);
    let names: Vec<String> = sqlx::query_scalar(SIMILAR_NAMES)
        .bind(company_id)
        .bind(normalize_name(name))
        .bind(except)
        .fetch_all(&mut *conn)
        .await?;
    Ok(names.iter().any(|n| name_key(n) == key))
}

async fn lock_name(
    conn: &mut PgConnection,
    company_id: Uuid,
    name: &str,
) -> Result<(), RepositoryError> {
    sqlx::query(LOCK_NAME)
        .bind(company_id)
        .bind(normalize_name(name))
        .execute(&mut *conn)
        .await?;
    Ok(())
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
        let mut conn = self.pool.acquire().await?;
        name_taken(&mut conn, company_id, name, except).await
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
            .bind(filter.ids.as_deref())
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .bind(company_id)
            .bind(filter.category.as_deref())
            .bind(filter.subcategory.as_deref())
            .bind(filter.search.as_deref())
            .bind(filter.ids.as_deref())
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
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_name(&mut tx, product.company_id(), product.name()).await?;
        if name_taken(&mut tx, product.company_id(), product.name(), None).await? {
            return Ok(Outcome::Refused(Refusal::ProductNameInUse));
        }
        let written = sqlx::query(INSERT)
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
            .await;
        if let Err(error) = written {
            return refuse_conflict(
                error.into(),
                "products_company_name_key",
                Refusal::ProductNameInUse,
            );
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn update(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let stored: Option<String> = sqlx::query_scalar(STORED_NAME)
            .bind(product.id())
            .bind(product.company_id())
            .fetch_optional(&mut *tx)
            .await?;
        if stored.is_some_and(|s| name_key(&s) != name_key(product.name())) {
            lock_name(&mut tx, product.company_id(), product.name()).await?;
            if name_taken(
                &mut tx,
                product.company_id(),
                product.name(),
                Some(product.id()),
            )
            .await?
            {
                return Ok(Outcome::Refused(Refusal::ProductNameInUse));
            }
        }
        let written = sqlx::query(UPDATE)
            .bind(product.id())
            .bind(product.company_id())
            .bind(product.name())
            .bind(product.normalized_name())
            .bind(product.deleted_at())
            .execute(&mut *tx)
            .await;
        if let Err(error) = written {
            return refuse_conflict(
                error.into(),
                "products_company_name_key",
                Refusal::ProductNameInUse,
            );
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn remove(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(LOCK)
            .bind(product.id())
            .bind(product.company_id())
            .execute(&mut *tx)
            .await?;
        let has_stock: bool = sqlx::query_scalar(HAS_STOCK)
            .bind(product.id())
            .bind(product.company_id())
            .fetch_one(&mut *tx)
            .await?;
        if has_stock {
            return Ok(Outcome::Refused(Refusal::ProductHasStock));
        }
        sqlx::query(UPDATE)
            .bind(product.id())
            .bind(product.company_id())
            .bind(product.name())
            .bind(product.normalized_name())
            .bind(product.deleted_at())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn purge(
        &self,
        product: &Product,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(LOCK)
            .bind(product.id())
            .bind(product.company_id())
            .execute(&mut *tx)
            .await?;
        let in_use: bool = sqlx::query_scalar(IN_USE)
            .bind(product.id())
            .bind(product.company_id())
            .fetch_one(&mut *tx)
            .await?;
        if in_use {
            return Ok(Outcome::Refused(Refusal::ProductInUse));
        }
        sqlx::query(DELETE_BALANCES)
            .bind(product.id())
            .bind(product.company_id())
            .execute(&mut *tx)
            .await?;
        sqlx::query(DELETE)
            .bind(product.id())
            .bind(product.company_id())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }
}
