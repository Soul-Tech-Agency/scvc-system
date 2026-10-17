use async_trait::async_trait;
use shared_kernel::{RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::conflict;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::enterprise::entities::area::Area;
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::entities::sector::Sector;
use crate::enterprise::entities::task::Task;

pub struct PgUnitOfWork {
    pool: PgPool,
}

impl PgUnitOfWork {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn expect_one(affected: u64, table: &str) -> Result<(), RepositoryError> {
    if affected == 1 {
        Ok(())
    } else {
        Err(conflict(table))
    }
}

async fn write_area(conn: &mut PgConnection, change: &Stored<Area>) -> Result<(), RepositoryError> {
    match change {
        Stored::New(area) => {
            sqlx::query(
                "INSERT INTO tasks.areas (id, company_id, name, created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(area.id())
            .bind(area.company_id())
            .bind(area.name())
            .bind(area.created_at())
            .bind(area.deleted_at())
            .execute(&mut *conn)
            .await?;
        }
        Stored::Changed(area) => {
            let locked: Option<bool> = sqlx::query_scalar(
                "SELECT deleted_at IS NULL FROM tasks.areas
                 WHERE id = $1 AND company_id = $2 FOR UPDATE",
            )
            .bind(area.id())
            .bind(area.company_id())
            .fetch_optional(&mut *conn)
            .await?;
            if locked != Some(true) {
                return Err(conflict("areas"));
            }
            if area.is_removed() {
                let in_use: bool = sqlx::query_scalar(
                    "SELECT EXISTS (
                       SELECT 1 FROM tasks.sectors WHERE area_id = $1 AND deleted_at IS NULL
                     )",
                )
                .bind(area.id())
                .fetch_one(&mut *conn)
                .await?;
                if in_use {
                    return Err(conflict("sectors_area_id_active"));
                }
            }
            let updated = sqlx::query(
                "UPDATE tasks.areas SET name = $3, deleted_at = $4
                 WHERE id = $1 AND company_id = $2",
            )
            .bind(area.id())
            .bind(area.company_id())
            .bind(area.name())
            .bind(area.deleted_at())
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "areas")?;
        }
    }
    Ok(())
}

async fn require_active_area(
    conn: &mut PgConnection,
    company_id: Uuid,
    area_id: Uuid,
) -> Result<(), RepositoryError> {
    let active: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM tasks.areas
         WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL FOR SHARE",
    )
    .bind(area_id)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?;
    active.map(|_| ()).ok_or_else(|| conflict("areas_active"))
}

struct PeopleTable {
    delete: &'static str,
    insert: &'static str,
}

const CARETAKERS: PeopleTable = PeopleTable {
    delete: "DELETE FROM tasks.sector_caretakers WHERE sector_id = $1",
    insert: "INSERT INTO tasks.sector_caretakers (sector_id, user_id, position)
             SELECT $1, person.user_id, person.ordinal - 1
             FROM unnest($2::uuid[]) WITH ORDINALITY AS person(user_id, ordinal)",
};

const RESPONSIBLES: PeopleTable = PeopleTable {
    delete: "DELETE FROM tasks.task_responsibles WHERE task_id = $1",
    insert: "INSERT INTO tasks.task_responsibles (task_id, user_id, position)
             SELECT $1, person.user_id, person.ordinal - 1
             FROM unnest($2::uuid[]) WITH ORDINALITY AS person(user_id, ordinal)",
};

async fn write_people(
    conn: &mut PgConnection,
    table: &PeopleTable,
    owner_id: Uuid,
    user_ids: &[Uuid],
) -> Result<(), RepositoryError> {
    sqlx::query(table.delete)
        .bind(owner_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query(table.insert)
        .bind(owner_id)
        .bind(user_ids)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn write_sector(
    conn: &mut PgConnection,
    change: &Stored<Sector>,
) -> Result<(), RepositoryError> {
    let sector = change.entity();
    if !sector.is_removed() {
        require_active_area(conn, sector.company_id(), sector.area_id()).await?;
    }
    match change {
        Stored::New(_) => {
            sqlx::query(
                "INSERT INTO tasks.sectors
                   (id, company_id, area_id, name, what_to_look_at, frequency_days, created_at,
                    deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(sector.id())
            .bind(sector.company_id())
            .bind(sector.area_id())
            .bind(sector.name())
            .bind(sector.what_to_look_at())
            .bind(sector.frequency_days())
            .bind(sector.created_at())
            .bind(sector.deleted_at())
            .execute(&mut *conn)
            .await?;
        }
        Stored::Changed(_) => {
            let updated = sqlx::query(
                "UPDATE tasks.sectors
                 SET area_id = $3, name = $4, what_to_look_at = $5, frequency_days = $6,
                     deleted_at = $7
                 WHERE id = $1 AND company_id = $2",
            )
            .bind(sector.id())
            .bind(sector.company_id())
            .bind(sector.area_id())
            .bind(sector.name())
            .bind(sector.what_to_look_at())
            .bind(sector.frequency_days())
            .bind(sector.deleted_at())
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "sectors")?;
        }
    }
    write_people(conn, &CARETAKERS, sector.id(), sector.caretaker_ids()).await
}

async fn write_observation(
    conn: &mut PgConnection,
    change: &Stored<Observation>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(observation) => {
            sqlx::query(
                "INSERT INTO tasks.observations
                   (id, company_id, date, record_of, record_of_id, sector_id, point, text,
                    situation, author_id, version, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
            )
            .bind(observation.id())
            .bind(observation.company_id())
            .bind(observation.date())
            .bind(observation.record_of().kind())
            .bind(observation.record_of().id())
            .bind(observation.sector_id())
            .bind(observation.point())
            .bind(observation.text())
            .bind(observation.situation().as_str())
            .bind(observation.author_id())
            .bind(observation.version())
            .bind(observation.created_at())
            .execute(&mut *conn)
            .await?;
        }
        Stored::Changed(observation) => {
            let updated = sqlx::query(
                "UPDATE tasks.observations
                 SET date = $4, sector_id = $5, point = $6, text = $7, situation = $8,
                     version = version + 1
                 WHERE id = $1 AND company_id = $2 AND version = $3",
            )
            .bind(observation.id())
            .bind(observation.company_id())
            .bind(observation.version())
            .bind(observation.date())
            .bind(observation.sector_id())
            .bind(observation.point())
            .bind(observation.text())
            .bind(observation.situation().as_str())
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "observations")?;
        }
    }
    Ok(())
}

async fn take_number(conn: &mut PgConnection, task: &Task) -> Result<(), RepositoryError> {
    let taken = sqlx::query(
        "INSERT INTO tasks.task_sequences AS sequence (company_id, last_number)
         VALUES ($1, $2)
         ON CONFLICT (company_id) DO UPDATE SET last_number = EXCLUDED.last_number
         WHERE sequence.last_number = EXCLUDED.last_number - 1",
    )
    .bind(task.company_id())
    .bind(task.number())
    .execute(&mut *conn)
    .await?;
    expect_one(taken.rows_affected(), "task_sequences")
}

async fn write_task(conn: &mut PgConnection, change: &Stored<Task>) -> Result<(), RepositoryError> {
    let task = change.entity();
    match change {
        Stored::New(_) => {
            take_number(conn, task).await?;
            sqlx::query(
                "INSERT INTO tasks.tasks
                   (id, company_id, number, title, description, notes, area_id, sector_id,
                    requester_id, priority, deadline, status, concluded_on, cancel_reason, origin,
                    origin_id, version, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                         $17, $18)",
            )
            .bind(task.id())
            .bind(task.company_id())
            .bind(task.number())
            .bind(task.title())
            .bind(task.description())
            .bind(task.notes())
            .bind(task.area_id())
            .bind(task.sector_id())
            .bind(task.requester_id())
            .bind(task.priority().as_str())
            .bind(task.deadline())
            .bind(task.status().as_str())
            .bind(task.concluded_on())
            .bind(task.cancel_reason())
            .bind(task.origin().kind())
            .bind(task.origin().id())
            .bind(task.version())
            .bind(task.created_at())
            .execute(&mut *conn)
            .await?;
        }
        Stored::Changed(_) => {
            let updated = sqlx::query(
                "UPDATE tasks.tasks
                 SET title = $4, description = $5, notes = $6, area_id = $7, sector_id = $8,
                     requester_id = $9, priority = $10, deadline = $11, status = $12,
                     concluded_on = $13, cancel_reason = $14, version = version + 1
                 WHERE id = $1 AND company_id = $2 AND version = $3",
            )
            .bind(task.id())
            .bind(task.company_id())
            .bind(task.version())
            .bind(task.title())
            .bind(task.description())
            .bind(task.notes())
            .bind(task.area_id())
            .bind(task.sector_id())
            .bind(task.requester_id())
            .bind(task.priority().as_str())
            .bind(task.deadline())
            .bind(task.status().as_str())
            .bind(task.concluded_on())
            .bind(task.cancel_reason())
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "tasks")?;
        }
    }
    write_people(conn, &RESPONSIBLES, task.id(), task.responsible_ids()).await
}

#[async_trait]
impl UnitOfWork for PgUnitOfWork {
    async fn commit(&self, changes: Changes) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        for change in &changes.areas {
            write_area(&mut tx, change).await?;
        }
        for change in &changes.sectors {
            write_sector(&mut tx, change).await?;
        }
        for change in &changes.observations {
            write_observation(&mut tx, change).await?;
        }
        for change in &changes.tasks {
            write_task(&mut tx, change).await?;
        }
        for action in &changes.actions {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
