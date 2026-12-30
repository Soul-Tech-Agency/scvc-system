use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::{self, Attempt, Stored};
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::write_idempotency::{self, WRITE_IDEMPOTENCY};
use super::{INBOX, conflict, corrupt, expect_one};
use crate::application::repositories::traits::application_repository::{
    ApplicationFilter, ApplicationRepository,
};
use crate::enterprise::entities::application::{Application, ApplicationRecord, ItemRecord};

#[derive(sqlx::FromRow)]
struct ApplicationRow {
    id: Uuid,
    company_id: Uuid,
    planting_id: Uuid,
    started_on: NaiveDate,
    ended_on: Option<NaiveDate>,
    applied_area_m2: i64,
    area_per_pump_m2: Option<i64>,
    operation: Option<String>,
    machine_id: Option<Uuid>,
    notes: Option<String>,
    stock_status: String,
    stock_rejection: Option<String>,
    rejected_product_id: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct ItemRow {
    application_id: Uuid,
    product_id: Uuid,
    dose_per_area: i64,
    dose_area_unit: String,
    quantity: i64,
    movement_id: Option<Uuid>,
    cost: Option<i64>,
}

macro_rules! columns {
    () => {
        "a.id, a.company_id, a.planting_id, a.started_on, a.ended_on,
    a.applied_area_m2, a.area_per_pump_m2, a.operation, a.machine_id, a.notes,
    a.stock_status, a.stock_rejection, a.rejected_product_id, a.version, a.created_at"
    };
}

macro_rules! filter {
    () => {
        " FROM farming.applications a
    JOIN farming.plantings pl ON pl.id = a.planting_id
    JOIN farming.fields f ON f.id = pl.field_id
    WHERE a.company_id = $1
      AND ($2::uuid IS NULL OR a.planting_id = $2)
      AND ($3::uuid IS NULL OR pl.field_id = $3)
      AND ($4::uuid IS NULL OR pl.harvest_id = $4)
      AND ($5::uuid IS NULL OR f.property_id = $5)
      AND ($6::uuid IS NULL OR EXISTS (
        SELECT 1 FROM farming.application_items i
        WHERE i.application_id = a.id AND i.product_id = $6
      ))
      AND ($7::text IS NULL OR a.stock_status = $7)
      AND ($8::date IS NULL OR a.started_on >= $8)
      AND ($9::date IS NULL OR a.started_on <= $9)"
    };
}

pub struct PgApplicationRepository {
    pool: PgPool,
}

impl PgApplicationRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn assemble(
        &self,
        rows: Vec<ApplicationRow>,
    ) -> Result<Vec<Application>, RepositoryError> {
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let item_rows: Vec<ItemRow> = sqlx::query_as(
            "SELECT application_id, product_id, dose_per_area, dose_area_unit, quantity,
                    movement_id, cost
             FROM farming.application_items WHERE application_id = ANY($1)
             ORDER BY application_id, position",
        )
        .bind(&ids)
        .fetch_all(&self.pool)
        .await?;
        let mut items: HashMap<Uuid, Vec<ItemRecord>> = HashMap::new();
        for row in item_rows {
            items
                .entry(row.application_id)
                .or_default()
                .push(ItemRecord {
                    product_id: row.product_id,
                    dose_per_area: row.dose_per_area,
                    dose_area_unit: row.dose_area_unit.parse().map_err(corrupt)?,
                    quantity: row.quantity,
                    movement_id: row.movement_id,
                    cost: row.cost,
                });
        }
        rows.into_iter()
            .map(|row| {
                Application::restore(ApplicationRecord {
                    items: items.remove(&row.id).unwrap_or_default(),
                    id: row.id,
                    company_id: row.company_id,
                    planting_id: row.planting_id,
                    started_on: row.started_on,
                    ended_on: row.ended_on,
                    applied_area_m2: row.applied_area_m2,
                    area_per_pump_m2: row.area_per_pump_m2,
                    operation: row
                        .operation
                        .as_deref()
                        .map(str::parse)
                        .transpose()
                        .map_err(corrupt)?,
                    machine_id: row.machine_id,
                    notes: row.notes,
                    stock_status: row.stock_status.parse().map_err(corrupt)?,
                    stock_rejection: row.stock_rejection,
                    rejected_product_id: row.rejected_product_id,
                    version: row.version,
                    created_at: row.created_at,
                })
                .map_err(corrupt)
            })
            .collect()
    }
}

async fn update(conn: &mut PgConnection, application: &Application) -> Result<(), RepositoryError> {
    let updated = sqlx::query(
        "UPDATE farming.applications
         SET stock_status = $4, stock_rejection = $5, rejected_product_id = $6,
             version = version + 1
         WHERE id = $1 AND company_id = $2 AND version = $3",
    )
    .bind(application.id())
    .bind(application.company_id())
    .bind(application.version())
    .bind(application.stock_status().as_str())
    .bind(application.stock_rejection())
    .bind(application.rejected_product_id())
    .execute(&mut *conn)
    .await?;
    expect_one(updated.rows_affected(), "applications")?;
    for item in application.items() {
        sqlx::query(
            "UPDATE farming.application_items SET movement_id = $3, cost = $4
             WHERE application_id = $1 AND product_id = $2",
        )
        .bind(application.id())
        .bind(item.product_id())
        .bind(item.movement_id())
        .bind(item.cost())
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

#[async_trait]
impl ApplicationRepository for PgApplicationRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Application>, RepositoryError> {
        let rows: Vec<ApplicationRow> = sqlx::query_as(concat!(
            "SELECT ",
            columns!(),
            " FROM farming.applications a WHERE a.company_id = $1 AND a.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        Ok(self.assemble(rows).await?.into_iter().next())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ApplicationFilter,
        page: &PageRequest,
    ) -> Result<Page<Application>, RepositoryError> {
        let status = filter.stock_status.map(|status| status.as_str());
        let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", filter!()))
            .bind(company_id)
            .bind(filter.planting_id)
            .bind(filter.field_id)
            .bind(filter.harvest_id)
            .bind(filter.property_id)
            .bind(filter.product_id)
            .bind(status)
            .bind(filter.started_from)
            .bind(filter.started_to)
            .fetch_one(&self.pool)
            .await?;
        let rows: Vec<ApplicationRow> = sqlx::query_as(concat!(
            "SELECT ",
            columns!(),
            filter!(),
            " ORDER BY a.started_on DESC, a.created_at DESC, a.id DESC LIMIT $10 OFFSET $11"
        ))
        .bind(company_id)
        .bind(filter.planting_id)
        .bind(filter.field_id)
        .bind(filter.harvest_id)
        .bind(filter.property_id)
        .bind(filter.product_id)
        .bind(status)
        .bind(filter.started_from)
        .bind(filter.started_to)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: self.assemble(rows).await?,
            total,
        })
    }

    async fn posted(
        &self,
        company_id: Uuid,
        planting_ids: &[Uuid],
    ) -> Result<Vec<Application>, RepositoryError> {
        let rows: Vec<ApplicationRow> = sqlx::query_as(concat!(
            "SELECT ",
            columns!(),
            " FROM farming.applications a
             WHERE a.company_id = $1 AND a.planting_id = ANY($2) AND a.stock_status = 'posted'
             ORDER BY a.started_on DESC, a.created_at DESC, a.id DESC"
        ))
        .bind(company_id)
        .bind(planting_ids)
        .fetch_all(&self.pool)
        .await?;
        self.assemble(rows).await
    }

    async fn in_use(&self, company_id: Uuid, planting_id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM farming.applications WHERE company_id = $1 AND planting_id = $2
             )",
        )
        .bind(company_id)
        .bind(planting_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        write_idempotency::find(&self.pool, attempt).await
    }

    async fn register(
        &self,
        application: &Application,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        attempt: Option<&Attempt>,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(attempt) = attempt {
            idempotency::claim(&mut tx, WRITE_IDEMPOTENCY, attempt, application.id()).await?;
        }
        let active: Option<Uuid> = sqlx::query_scalar(
            "SELECT pl.id FROM farming.plantings pl
             JOIN farming.fields f ON f.id = pl.field_id
             WHERE pl.id = $1 AND pl.company_id = $2
               AND pl.deleted_at IS NULL AND f.deleted_at IS NULL
             FOR SHARE",
        )
        .bind(application.planting_id())
        .bind(application.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        if active.is_none() {
            return Err(conflict("plantings_active"));
        }
        sqlx::query(
            "INSERT INTO farming.applications
               (id, company_id, planting_id, started_on, ended_on, applied_area_m2,
                area_per_pump_m2, operation, notes, stock_status, stock_rejection,
                rejected_product_id, version, created_at, machine_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
        )
        .bind(application.id())
        .bind(application.company_id())
        .bind(application.planting_id())
        .bind(application.started_on())
        .bind(application.ended_on())
        .bind(application.applied_area_m2())
        .bind(application.area_per_pump_m2())
        .bind(application.operation().map(|operation| operation.as_str()))
        .bind(application.notes())
        .bind(application.stock_status().as_str())
        .bind(application.stock_rejection())
        .bind(application.rejected_product_id())
        .bind(application.version())
        .bind(application.created_at())
        .bind(application.machine_id())
        .execute(&mut *tx)
        .await?;
        for (position, item) in application.items().iter().enumerate() {
            sqlx::query(
                "INSERT INTO farming.application_items
                   (application_id, product_id, position, dose_per_area, dose_area_unit,
                    quantity, movement_id, cost)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(application.id())
            .bind(item.product_id())
            .bind(i32::try_from(position).unwrap_or(i32::MAX))
            .bind(item.dose_per_area())
            .bind(item.dose_area_unit().as_str())
            .bind(item.quantity())
            .bind(item.movement_id())
            .bind(item.cost())
            .execute(&mut *tx)
            .await?;
        }
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        application: &Application,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        update(&mut tx, application).await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn apply(
        &self,
        application: &Application,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        update(&mut tx, application).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<bool, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await
    }
}
