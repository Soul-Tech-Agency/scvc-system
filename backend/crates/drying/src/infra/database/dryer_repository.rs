use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{conflict, like_pattern};
use crate::application::repositories::traits::DryerRepository;
use crate::enterprise::entities::dryer::{Dryer, DryerRecord};

macro_rules! dryer_select {
    () => {
        "SELECT id, company_id, name, temperature_1_name, temperature_2_name,
                temperature_3_name, created_at, deleted_at
         FROM drying.dryers "
    };
}

#[derive(sqlx::FromRow)]
struct DryerRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    temperature_1_name: String,
    temperature_2_name: String,
    temperature_3_name: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<DryerRow> for Dryer {
    fn from(row: DryerRow) -> Self {
        Dryer::restore(DryerRecord {
            id: row.id,
            company_id: row.company_id,
            name: row.name,
            temperature_names: [
                row.temperature_1_name,
                row.temperature_2_name,
                row.temperature_3_name,
            ],
            created_at: row.created_at,
            deleted_at: row.deleted_at,
        })
    }
}

pub struct PgDryerRepository {
    pool: PgPool,
}

impl PgDryerRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DryerRepository for PgDryerRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Dryer>, RepositoryError> {
        let row: Option<DryerRow> = sqlx::query_as(concat!(
            dryer_select!(),
            "WHERE company_id = $1 AND id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(Dryer::from))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Dryer>, RepositoryError> {
        let rows: Vec<DryerRow> = sqlx::query_as(concat!(
            dryer_select!(),
            "WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Dryer::from).collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        search: Option<&str>,
        page: &PageRequest,
    ) -> Result<Page<Dryer>, RepositoryError> {
        let search = search.map(like_pattern);
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM drying.dryers
             WHERE company_id = $1 AND deleted_at IS NULL
               AND ($2::text IS NULL OR name ILIKE $2 ESCAPE '\\')",
        )
        .bind(company_id)
        .bind(search.as_deref())
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<DryerRow> = sqlx::query_as(concat!(
            dryer_select!(),
            "WHERE company_id = $1 AND deleted_at IS NULL
               AND ($2::text IS NULL OR name ILIKE $2 ESCAPE '\\')
             ORDER BY lower(name), id
             LIMIT $3 OFFSET $4"
        ))
        .bind(company_id)
        .bind(search.as_deref())
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: rows.into_iter().map(Dryer::from).collect(),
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
               SELECT 1 FROM drying.dryers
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

    async fn register(
        &self,
        dryer: &Dryer,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let [first, second, third] = dryer.temperature_names();
        sqlx::query(
            "INSERT INTO drying.dryers (id, company_id, name, temperature_1_name,
               temperature_2_name, temperature_3_name, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(dryer.id())
        .bind(dryer.company_id())
        .bind(dryer.name())
        .bind(first)
        .bind(second)
        .bind(third)
        .bind(dryer.created_at())
        .bind(dryer.deleted_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(&self, dryer: &Dryer, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let [first, second, third] = dryer.temperature_names();
        let updated = sqlx::query(
            "UPDATE drying.dryers SET name = $3, temperature_1_name = $4,
               temperature_2_name = $5, temperature_3_name = $6, deleted_at = $7
             WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL",
        )
        .bind(dryer.company_id())
        .bind(dryer.id())
        .bind(dryer.name())
        .bind(first)
        .bind(second)
        .bind(third)
        .bind(dryer.deleted_at())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(conflict("dryer"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge(
        &self,
        dryer: &Dryer,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let locked: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM drying.dryers WHERE company_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(dryer.company_id())
        .bind(dryer.id())
        .fetch_optional(&mut *tx)
        .await?;
        if locked.is_none() {
            return Err(conflict("dryer"));
        }
        let used: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM drying.shifts WHERE dryer_id = $1)")
                .bind(dryer.id())
                .fetch_one(&mut *tx)
                .await?;
        if used {
            return Ok(false);
        }
        sqlx::query("DELETE FROM drying.dryers WHERE id = $1")
            .bind(dryer.id())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }
}
