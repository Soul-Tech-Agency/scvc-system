use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{corrupt, expect_one, like_pattern};
use crate::application::repositories::traits::machine_repository::{
    MachineFilter, MachineRepository,
};
use crate::enterprise::entities::machine::{Machine, MachineRecord};

#[derive(sqlx::FromRow)]
struct MachineRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    kind: String,
    identification: Option<String>,
    active: bool,
    version: i64,
    created_at: DateTime<Utc>,
}

impl MachineRow {
    fn into_machine(self) -> Result<Machine, RepositoryError> {
        Machine::restore(MachineRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            kind: self.kind.parse().map_err(corrupt)?,
            identification: self.identification,
            active: self.active,
            version: self.version,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgMachineRepository {
    pool: PgPool,
}

impl PgMachineRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl MachineRepository for PgMachineRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Machine>, RepositoryError> {
        let row: Option<MachineRow> = sqlx::query_as(
            "SELECT id, company_id, name, kind, identification, active, version, created_at
             FROM farming.machines WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(MachineRow::into_machine).transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Machine>, RepositoryError> {
        let rows: Vec<MachineRow> = sqlx::query_as(
            "SELECT id, company_id, name, kind, identification, active, version, created_at
             FROM farming.machines WHERE company_id = $1 AND id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(MachineRow::into_machine).collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &MachineFilter,
        page: &PageRequest,
    ) -> Result<Page<Machine>, RepositoryError> {
        let pattern = filter.search.as_deref().map(like_pattern);
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM farming.machines
             WHERE company_id = $1 AND ($2::boolean IS NULL OR active = $2)
               AND ($3::text IS NULL OR name ILIKE $3 OR identification ILIKE $3)",
        )
        .bind(company_id)
        .bind(filter.active)
        .bind(&pattern)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<MachineRow> = sqlx::query_as(
            "SELECT id, company_id, name, kind, identification, active, version, created_at
             FROM farming.machines
             WHERE company_id = $1 AND ($2::boolean IS NULL OR active = $2)
               AND ($3::text IS NULL OR name ILIKE $3 OR identification ILIKE $3)
             ORDER BY name, id
             LIMIT $4 OFFSET $5",
        )
        .bind(company_id)
        .bind(filter.active)
        .bind(&pattern)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(MachineRow::into_machine)
                .collect::<Result<_, _>>()?,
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
               SELECT 1 FROM farming.machines
               WHERE company_id = $1 AND lower(name) = lower($2)
                 AND ($3::uuid IS NULL OR id <> $3)
             )",
        )
        .bind(company_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn register(
        &self,
        machine: &Machine,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO farming.machines
               (id, company_id, name, kind, identification, active, version, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(machine.id())
        .bind(machine.company_id())
        .bind(machine.name())
        .bind(machine.kind().as_str())
        .bind(machine.identification())
        .bind(machine.is_active())
        .bind(machine.version())
        .bind(machine.created_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        machine: &Machine,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE farming.machines
             SET name = $4, kind = $5, identification = $6, active = $7, version = version + 1
             WHERE id = $1 AND company_id = $2 AND version = $3",
        )
        .bind(machine.id())
        .bind(machine.company_id())
        .bind(machine.version())
        .bind(machine.name())
        .bind(machine.kind().as_str())
        .bind(machine.identification())
        .bind(machine.is_active())
        .execute(&mut *tx)
        .await?;
        expect_one(updated.rows_affected(), "machines")?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
