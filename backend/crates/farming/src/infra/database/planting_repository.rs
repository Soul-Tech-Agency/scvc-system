use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{conflict, corrupt, expect_one};
use crate::application::repositories::traits::planting_repository::{
    PlantingFilter, PlantingRepository,
};
use crate::enterprise::entities::planting::{Planting, PlantingRecord};

#[derive(sqlx::FromRow)]
struct PlantingRow {
    id: Uuid,
    company_id: Uuid,
    field_id: Uuid,
    harvest_id: Uuid,
    planted_area_m2: i64,
    planted_on: Option<NaiveDate>,
    cultivar: Option<String>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl PlantingRow {
    fn into_planting(self) -> Result<Planting, RepositoryError> {
        Planting::restore(PlantingRecord {
            id: self.id,
            company_id: self.company_id,
            field_id: self.field_id,
            harvest_id: self.harvest_id,
            planted_area_m2: self.planted_area_m2,
            planted_on: self.planted_on,
            cultivar: self.cultivar,
            version: self.version,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

async fn lock_unused(
    tx: &mut sqlx::PgConnection,
    planting: &Planting,
) -> Result<(), RepositoryError> {
    sqlx::query("SELECT id FROM farming.plantings WHERE id = $1 AND company_id = $2 FOR UPDATE")
        .bind(planting.id())
        .bind(planting.company_id())
        .execute(&mut *tx)
        .await?;
    let used: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM farming.applications WHERE planting_id = $1)
             OR EXISTS (SELECT 1 FROM farming.harvest_records WHERE planting_id = $1)",
    )
    .bind(planting.id())
    .fetch_one(&mut *tx)
    .await?;
    if used {
        return Err(conflict("applications_planting_id"));
    }
    Ok(())
}

pub struct PgPlantingRepository {
    pool: PgPool,
}

impl PgPlantingRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PlantingRepository for PgPlantingRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Planting>, RepositoryError> {
        let row: Option<PlantingRow> = sqlx::query_as(
            "SELECT id, company_id, field_id, harvest_id, planted_area_m2, planted_on, cultivar,
                    version, created_at, deleted_at
             FROM farming.plantings WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(PlantingRow::into_planting).transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Planting>, RepositoryError> {
        let rows: Vec<PlantingRow> = sqlx::query_as(
            "SELECT id, company_id, field_id, harvest_id, planted_area_m2, planted_on, cultivar,
                    version, created_at, deleted_at
             FROM farming.plantings WHERE company_id = $1 AND id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(PlantingRow::into_planting).collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PlantingFilter,
    ) -> Result<Vec<Planting>, RepositoryError> {
        let rows: Vec<PlantingRow> = sqlx::query_as(
            "SELECT pl.id, pl.company_id, pl.field_id, pl.harvest_id, pl.planted_area_m2,
                    pl.planted_on, pl.cultivar, pl.version, pl.created_at, pl.deleted_at
             FROM farming.plantings pl
             JOIN farming.fields f ON f.id = pl.field_id AND f.company_id = pl.company_id
             WHERE pl.company_id = $1 AND pl.deleted_at IS NULL
               AND ($2::uuid IS NULL OR pl.field_id = $2)
               AND ($3::uuid IS NULL OR pl.harvest_id = $3)
               AND ($4::uuid IS NULL OR f.property_id = $4)
             ORDER BY pl.id",
        )
        .bind(company_id)
        .bind(filter.field_id)
        .bind(filter.harvest_id)
        .bind(filter.property_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(PlantingRow::into_planting).collect()
    }

    async fn exists(
        &self,
        company_id: Uuid,
        field_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM farming.plantings
               WHERE company_id = $1 AND field_id = $2 AND harvest_id = $3
                 AND deleted_at IS NULL
             )",
        )
        .bind(company_id)
        .bind(field_id)
        .bind(harvest_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn register(
        &self,
        planting: &Planting,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let active: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM farming.fields
             WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL FOR SHARE",
        )
        .bind(planting.field_id())
        .bind(planting.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        if active.is_none() {
            return Err(conflict("fields_active"));
        }
        sqlx::query(
            "INSERT INTO farming.plantings
               (id, company_id, field_id, harvest_id, planted_area_m2, planted_on, cultivar,
                version, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(planting.id())
        .bind(planting.company_id())
        .bind(planting.field_id())
        .bind(planting.harvest_id())
        .bind(planting.planted_area_m2())
        .bind(planting.planted_on())
        .bind(planting.cultivar())
        .bind(planting.version())
        .bind(planting.created_at())
        .bind(planting.deleted_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        planting: &Planting,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if planting.is_removed() {
            lock_unused(&mut tx, planting).await?;
        }
        let updated = sqlx::query(
            "UPDATE farming.plantings
             SET planted_area_m2 = $4, planted_on = $5, cultivar = $6, deleted_at = $7,
                 version = version + 1
             WHERE id = $1 AND company_id = $2 AND version = $3 AND deleted_at IS NULL",
        )
        .bind(planting.id())
        .bind(planting.company_id())
        .bind(planting.version())
        .bind(planting.planted_area_m2())
        .bind(planting.planted_on())
        .bind(planting.cultivar())
        .bind(planting.deleted_at())
        .execute(&mut *tx)
        .await?;
        expect_one(updated.rows_affected(), "plantings")?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge(
        &self,
        planting: &Planting,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_unused(&mut tx, planting).await?;
        let purged = sqlx::query(
            "UPDATE farming.plantings SET deleted_at = $4, version = version + 1
             WHERE id = $1 AND company_id = $2 AND version = $3",
        )
        .bind(planting.id())
        .bind(planting.company_id())
        .bind(planting.version())
        .bind(planting.deleted_at())
        .execute(&mut *tx)
        .await?;
        expect_one(purged.rows_affected(), "plantings")?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
