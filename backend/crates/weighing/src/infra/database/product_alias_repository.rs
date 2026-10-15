use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::traits::product_alias_repository::{
    ProductAliasFilter, ProductAliasRepository,
};
use crate::enterprise::entities::product_alias::{ProductAlias, ProductAliasRecord};

macro_rules! select_aliases {
    () => {
        "SELECT id, company_id, scale_id, external_id, name, product_id, created_at
         FROM weighing.product_aliases"
    };
}

macro_rules! filter_aliases {
    () => {
        concat!(
            " WHERE company_id = $1
            AND ($2::uuid IS NULL OR scale_id = $2)
            AND ($3::boolean IS NULL OR (product_id IS NOT NULL) = $3)
            AND ($4::uuid IS NULL OR product_id = $4)
            AND ($5::text IS NULL OR normalized_name LIKE '%' || $5 || '%'
                 OR ",
            normalized_code!(),
            " LIKE '%' || $5 || '%')"
        )
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct ProductAliasRow {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    name: Option<String>,
    product_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

impl ProductAliasRow {
    pub(super) fn into_alias(self) -> Result<ProductAlias, RepositoryError> {
        ProductAlias::restore(ProductAliasRecord {
            id: self.id,
            company_id: self.company_id,
            scale_id: self.scale_id,
            external_id: self.external_id,
            name: self.name,
            product_id: self.product_id,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgProductAliasRepository {
    pool: PgPool,
}

impl PgProductAliasRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ProductAliasRepository for PgProductAliasRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ProductAlias>, RepositoryError> {
        sqlx::query_as::<_, ProductAliasRow>(concat!(
            select_aliases!(),
            " WHERE company_id = $1 AND id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(ProductAliasRow::into_alias)
        .transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<ProductAlias>, RepositoryError> {
        sqlx::query_as::<_, ProductAliasRow>(concat!(
            select_aliases!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ProductAliasRow::into_alias)
        .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ProductAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<ProductAlias>, RepositoryError> {
        let search = filter.search.as_ref().map(|search| search.as_str());
        let items = sqlx::query_as::<_, ProductAliasRow>(concat!(
            select_aliases!(),
            filter_aliases!(),
            " ORDER BY created_at DESC, id DESC LIMIT $6 OFFSET $7"
        ))
        .bind(company_id)
        .bind(filter.scale_id)
        .bind(filter.linked)
        .bind(filter.product_id)
        .bind(search)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ProductAliasRow::into_alias)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM weighing.product_aliases",
            filter_aliases!()
        ))
        .bind(company_id)
        .bind(filter.scale_id)
        .bind(filter.linked)
        .bind(filter.product_id)
        .bind(search)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn save(
        &self,
        alias: &ProductAlias,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE weighing.product_aliases SET product_id = $3
             WHERE id = $1 AND company_id = $2",
        )
        .bind(alias.id())
        .bind(alias.company_id())
        .bind(alias.product_id())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(RepositoryError::Conflict(
                "weighing.product_aliases".to_string(),
            ));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn count_linked(
        &self,
        company_id: Uuid,
        product_id: Uuid,
    ) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT count(*) FROM weighing.product_aliases
             WHERE company_id = $1 AND product_id = $2",
        )
        .bind(company_id)
        .bind(product_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn unlink_product(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        sqlx::query(
            "UPDATE weighing.product_aliases SET product_id = NULL
             WHERE company_id = $1 AND product_id = $2",
        )
        .bind(company_id)
        .bind(product_id)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }
}
