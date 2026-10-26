use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{conflict, corrupt, expect_one, like_pattern};
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::enterprise::entities::property::{Property, PropertyRecord};

#[derive(sqlx::FromRow)]
struct PropertyRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl PropertyRow {
    fn into_property(self) -> Result<Property, RepositoryError> {
        Property::restore(PropertyRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

fn properties(rows: Vec<PropertyRow>) -> Result<Vec<Property>, RepositoryError> {
    rows.into_iter().map(PropertyRow::into_property).collect()
}

pub struct PgPropertyRepository {
    pool: PgPool,
}

impl PgPropertyRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PropertyRepository for PgPropertyRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Property>, RepositoryError> {
        let row: Option<PropertyRow> = sqlx::query_as(
            "SELECT id, company_id, name, created_at, deleted_at FROM farming.properties
             WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(PropertyRow::into_property).transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Property>, RepositoryError> {
        let rows: Vec<PropertyRow> = sqlx::query_as(
            "SELECT id, company_id, name, created_at, deleted_at FROM farming.properties
             WHERE company_id = $1 AND id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        properties(rows)
    }

    async fn list(
        &self,
        company_id: Uuid,
        search: Option<&str>,
        page: &PageRequest,
    ) -> Result<Page<Property>, RepositoryError> {
        let pattern = search.map(like_pattern);
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM farming.properties
             WHERE company_id = $1 AND deleted_at IS NULL
               AND ($2::text IS NULL OR name ILIKE $2)",
        )
        .bind(company_id)
        .bind(&pattern)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<PropertyRow> = sqlx::query_as(
            "SELECT id, company_id, name, created_at, deleted_at FROM farming.properties
             WHERE company_id = $1 AND deleted_at IS NULL
               AND ($2::text IS NULL OR name ILIKE $2)
             ORDER BY name, id
             LIMIT $3 OFFSET $4",
        )
        .bind(company_id)
        .bind(&pattern)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: properties(rows)?,
            total,
        })
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM farming.properties
               WHERE company_id = $1 AND deleted_at IS NULL AND name = $2
                 AND ($3::uuid IS NULL OR id <> $3)
             )",
        )
        .bind(company_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM farming.fields WHERE company_id = $1 AND property_id = $2
             )",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn register(
        &self,
        property: &Property,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO farming.properties (id, company_id, name, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(property.id())
        .bind(property.company_id())
        .bind(property.name())
        .bind(property.created_at())
        .bind(property.deleted_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        property: &Property,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE farming.properties SET name = $3, deleted_at = $4
             WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL",
        )
        .bind(property.id())
        .bind(property.company_id())
        .bind(property.name())
        .bind(property.deleted_at())
        .execute(&mut *tx)
        .await?;
        expect_one(updated.rows_affected(), "properties")?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge(
        &self,
        property: &Property,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let locked: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM farming.properties WHERE id = $1 AND company_id = $2 FOR UPDATE",
        )
        .bind(property.id())
        .bind(property.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        if locked.is_none() {
            return Err(conflict("properties"));
        }
        sqlx::query("DELETE FROM farming.properties WHERE id = $1 AND company_id = $2")
            .bind(property.id())
            .bind(property.company_id())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
