use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::discount_alias_repository::{
    DiscountAliasFilter, DiscountAliasRepository,
};
use crate::enterprise::entities::discount_alias::{DiscountAlias, DiscountAliasRecord};

macro_rules! select_aliases {
    () => {
        "SELECT id, company_id, scale_id, external_id, name, created_at
         FROM weighing.discount_aliases"
    };
}

macro_rules! filter_aliases {
    () => {
        concat!(
            " WHERE company_id = $1
            AND ($2::uuid IS NULL OR scale_id = $2)
            AND ($3::text IS NULL OR normalized_name LIKE '%' || $3 || '%'
                 OR ",
            normalized_code!(),
            " LIKE '%' || $3 || '%')"
        )
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct DiscountAliasRow {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    name: Option<String>,
    created_at: DateTime<Utc>,
}

impl DiscountAliasRow {
    pub(super) fn into_alias(self) -> Result<DiscountAlias, RepositoryError> {
        DiscountAlias::restore(DiscountAliasRecord {
            id: self.id,
            company_id: self.company_id,
            scale_id: self.scale_id,
            external_id: self.external_id,
            name: self.name,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgDiscountAliasRepository {
    pool: PgPool,
}

impl PgDiscountAliasRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DiscountAliasRepository for PgDiscountAliasRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<DiscountAlias>, RepositoryError> {
        sqlx::query_as::<_, DiscountAliasRow>(concat!(
            select_aliases!(),
            " WHERE company_id = $1 AND id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(DiscountAliasRow::into_alias)
        .transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<DiscountAlias>, RepositoryError> {
        sqlx::query_as::<_, DiscountAliasRow>(concat!(
            select_aliases!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(DiscountAliasRow::into_alias)
        .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &DiscountAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<DiscountAlias>, RepositoryError> {
        let search = filter.search.as_ref().map(|search| search.as_str());
        let items = sqlx::query_as::<_, DiscountAliasRow>(concat!(
            select_aliases!(),
            filter_aliases!(),
            " ORDER BY created_at DESC, id DESC LIMIT $4 OFFSET $5"
        ))
        .bind(company_id)
        .bind(filter.scale_id)
        .bind(search)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(DiscountAliasRow::into_alias)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM weighing.discount_aliases",
            filter_aliases!()
        ))
        .bind(company_id)
        .bind(filter.scale_id)
        .bind(search)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }
}
