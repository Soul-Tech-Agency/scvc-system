use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::area_repository::AreaRepository;
use crate::enterprise::entities::area::{Area, AreaRecord};

#[derive(sqlx::FromRow)]
pub(super) struct AreaRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl AreaRow {
    fn into_area(self) -> Result<Area, RepositoryError> {
        Area::restore(AreaRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

fn areas(rows: Vec<AreaRow>) -> Result<Vec<Area>, RepositoryError> {
    rows.into_iter().map(AreaRow::into_area).collect()
}

pub struct PgAreaRepository {
    pool: PgPool,
}

impl PgAreaRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl AreaRepository for PgAreaRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Area>, RepositoryError> {
        let row: Option<AreaRow> = sqlx::query_as(
            "SELECT id, company_id, name, created_at, deleted_at FROM tasks.areas
             WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(AreaRow::into_area).transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Area>, RepositoryError> {
        let rows: Vec<AreaRow> = sqlx::query_as(
            "SELECT id, company_id, name, created_at, deleted_at FROM tasks.areas
             WHERE company_id = $1 AND id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        areas(rows)
    }

    async fn list(
        &self,
        company_id: Uuid,
        include_removed: bool,
        page: &PageRequest,
    ) -> Result<Page<Area>, RepositoryError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM tasks.areas
             WHERE company_id = $1 AND ($2 OR deleted_at IS NULL)",
        )
        .bind(company_id)
        .bind(include_removed)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<AreaRow> = sqlx::query_as(
            "SELECT id, company_id, name, created_at, deleted_at FROM tasks.areas
             WHERE company_id = $1 AND ($2 OR deleted_at IS NULL)
             ORDER BY lower(name), id
             LIMIT $3 OFFSET $4",
        )
        .bind(company_id)
        .bind(include_removed)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: areas(rows)?,
            total,
        })
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        let taken = sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM tasks.areas
               WHERE company_id = $1 AND deleted_at IS NULL AND lower(name) = lower($2)
                 AND ($3::uuid IS NULL OR id <> $3)
             )",
        )
        .bind(company_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?;
        Ok(taken)
    }
}
