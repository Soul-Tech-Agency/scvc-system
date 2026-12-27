use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{conflict, corrupt, expect_one, like_pattern};
use crate::application::repositories::traits::field_repository::{FieldFilter, FieldRepository};
use crate::enterprise::entities::field::{Field, FieldRecord};

#[derive(sqlx::FromRow)]
struct FieldRow {
    id: Uuid,
    company_id: Uuid,
    property_id: Option<Uuid>,
    name: String,
    area_m2: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl FieldRow {
    fn into_field(self) -> Result<Field, RepositoryError> {
        Field::restore(FieldRecord {
            id: self.id,
            company_id: self.company_id,
            property_id: self.property_id,
            name: self.name,
            area_m2: self.area_m2,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

fn fields(rows: Vec<FieldRow>) -> Result<Vec<Field>, RepositoryError> {
    rows.into_iter().map(FieldRow::into_field).collect()
}

macro_rules! filter_fields {
    () => {
        " WHERE f.company_id = $1 AND f.deleted_at IS NULL
            AND ($2::uuid IS NULL OR f.property_id = $2)
            AND (NOT $3 OR f.property_id IS NULL)
            AND ($4::text IS NULL OR f.name ILIKE $4)"
    };
}

async fn lock_property(conn: &mut PgConnection, field: &Field) -> Result<(), RepositoryError> {
    let Some(property_id) = field.property_id() else {
        return Ok(());
    };
    let locked: Option<Uuid> = sqlx::query_scalar(
        "SELECT p.id FROM farming.properties p
         WHERE p.id = $1 AND p.company_id = $2
           AND (p.deleted_at IS NULL
                OR EXISTS (SELECT 1 FROM farming.fields f WHERE f.id = $3 AND f.property_id = p.id))
         FOR SHARE",
    )
    .bind(property_id)
    .bind(field.company_id())
    .bind(field.id())
    .fetch_optional(&mut *conn)
    .await?;
    locked
        .map(|_| ())
        .ok_or_else(|| conflict("properties_active"))
}

pub struct PgFieldRepository {
    pool: PgPool,
}

impl PgFieldRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl FieldRepository for PgFieldRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Field>, RepositoryError> {
        let row: Option<FieldRow> = sqlx::query_as(
            "SELECT id, company_id, property_id, name, area_m2, created_at, deleted_at
             FROM farming.fields WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(FieldRow::into_field).transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Field>, RepositoryError> {
        let rows: Vec<FieldRow> = sqlx::query_as(
            "SELECT id, company_id, property_id, name, area_m2, created_at, deleted_at
             FROM farming.fields WHERE company_id = $1 AND id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        fields(rows)
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &FieldFilter,
        page: &PageRequest,
    ) -> Result<Page<Field>, RepositoryError> {
        let pattern = filter.search.as_deref().map(like_pattern);
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM farming.fields f",
            filter_fields!()
        ))
        .bind(company_id)
        .bind(filter.property_id)
        .bind(filter.without_property)
        .bind(&pattern)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<FieldRow> = sqlx::query_as(concat!(
            "SELECT f.id, f.company_id, f.property_id, f.name, f.area_m2, f.created_at,
                    f.deleted_at
             FROM farming.fields f
             LEFT JOIN farming.properties p ON p.id = f.property_id",
            filter_fields!(),
            " ORDER BY p.name NULLS FIRST, f.name, f.id LIMIT $5 OFFSET $6"
        ))
        .bind(company_id)
        .bind(filter.property_id)
        .bind(filter.without_property)
        .bind(&pattern)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: fields(rows)?,
            total,
        })
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        property_id: Option<Uuid>,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM farming.fields
               WHERE company_id = $1 AND deleted_at IS NULL
                 AND property_id IS NOT DISTINCT FROM $2 AND lower(name) = lower($3)
                 AND ($4::uuid IS NULL OR id <> $4)
             )",
        )
        .bind(company_id)
        .bind(property_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM farming.plantings WHERE company_id = $1 AND field_id = $2
             )",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn register(
        &self,
        field: &Field,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_property(&mut tx, field).await?;
        sqlx::query(
            "INSERT INTO farming.fields
               (id, company_id, property_id, name, area_m2, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(field.id())
        .bind(field.company_id())
        .bind(field.property_id())
        .bind(field.name())
        .bind(field.area_m2())
        .bind(field.created_at())
        .bind(field.deleted_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(&self, field: &Field, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_property(&mut tx, field).await?;
        let updated = sqlx::query(
            "UPDATE farming.fields SET property_id = $3, name = $4, area_m2 = $5, deleted_at = $6
             WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL",
        )
        .bind(field.id())
        .bind(field.company_id())
        .bind(field.property_id())
        .bind(field.name())
        .bind(field.area_m2())
        .bind(field.deleted_at())
        .execute(&mut *tx)
        .await?;
        expect_one(updated.rows_affected(), "fields")?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge(&self, field: &Field, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let deleted = sqlx::query("DELETE FROM farming.fields WHERE id = $1 AND company_id = $2")
            .bind(field.id())
            .bind(field.company_id())
            .execute(&mut *tx)
            .await?;
        expect_one(deleted.rows_affected(), "fields")?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
