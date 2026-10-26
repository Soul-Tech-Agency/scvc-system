use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{conflict, like_pattern};
use crate::application::repositories::traits::SiloRepository;
use crate::enterprise::entities::silo::{Silo, SiloRecord};

macro_rules! silo_select {
    () => {
        "SELECT id, company_id, name, created_at, deleted_at FROM drying.silos "
    };
}

#[derive(sqlx::FromRow)]
struct SiloRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<SiloRow> for Silo {
    fn from(row: SiloRow) -> Self {
        Silo::restore(SiloRecord {
            id: row.id,
            company_id: row.company_id,
            name: row.name,
            created_at: row.created_at,
            deleted_at: row.deleted_at,
        })
    }
}

pub struct PgSiloRepository {
    pool: PgPool,
}

impl PgSiloRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SiloRepository for PgSiloRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Silo>, RepositoryError> {
        let row: Option<SiloRow> =
            sqlx::query_as(concat!(silo_select!(), "WHERE company_id = $1 AND id = $2"))
                .bind(company_id)
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.map(Silo::from))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Silo>, RepositoryError> {
        let rows: Vec<SiloRow> = sqlx::query_as(concat!(
            silo_select!(),
            "WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Silo::from).collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        search: Option<&str>,
        page: &PageRequest,
    ) -> Result<Page<Silo>, RepositoryError> {
        let search = search.map(like_pattern);
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM drying.silos
             WHERE company_id = $1 AND deleted_at IS NULL
               AND ($2::text IS NULL OR name ILIKE $2 ESCAPE '\\')",
        )
        .bind(company_id)
        .bind(search.as_deref())
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<SiloRow> = sqlx::query_as(concat!(
            silo_select!(),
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
            items: rows.into_iter().map(Silo::from).collect(),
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
               SELECT 1 FROM drying.silos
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

    async fn register(&self, silo: &Silo, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO drying.silos (id, company_id, name, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(silo.id())
        .bind(silo.company_id())
        .bind(silo.name())
        .bind(silo.created_at())
        .bind(silo.deleted_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(&self, silo: &Silo, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE drying.silos SET name = $3, deleted_at = $4
             WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL",
        )
        .bind(silo.company_id())
        .bind(silo.id())
        .bind(silo.name())
        .bind(silo.deleted_at())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(conflict("silo"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge(&self, silo: &Silo, action: &ActionPerformed) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let locked: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM drying.silos WHERE company_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(silo.company_id())
        .bind(silo.id())
        .fetch_optional(&mut *tx)
        .await?;
        if locked.is_none() {
            return Err(conflict("silo"));
        }
        let used: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM drying.readings WHERE silo_id = $1)")
                .bind(silo.id())
                .fetch_one(&mut *tx)
                .await?;
        if used {
            return Ok(false);
        }
        sqlx::query("DELETE FROM drying.silos WHERE id = $1")
            .bind(silo.id())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }
}
