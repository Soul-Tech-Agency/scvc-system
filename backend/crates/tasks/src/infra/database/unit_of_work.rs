use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{self, Attempt};
use shared_kernel::{CallerKind, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::conflict;
use super::write_idempotency::{self, WRITE_IDEMPOTENCY};
use crate::application::repositories::traits::unit_of_work::{
    Changes, ROUTINE_LIMIT_CONFLICT, Stored, TaskToNumber, UnitOfWork,
};
use crate::enterprise::entities::area::Area;
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::entities::routine::{MAX_ACTIVE_ROUTINES, Routine};
use crate::enterprise::entities::routine_run::{RoutineRun, RunItem};
use crate::enterprise::entities::sector::Sector;
use crate::enterprise::entities::task::Task;
use crate::enterprise::entities::task_event::TaskEvent;
use crate::enterprise::value_objects::person_ref::PersonRef;
use crate::enterprise::value_objects::record_of::RecordOf;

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

/// Rewrites the people of one owner row in `table` (`{owner}_id`, `user_id`, `partner_id`,
/// `position`): a member reference fills `user_id`, an employee one `partner_id`.
async fn write_people(
    conn: &mut PgConnection,
    table: &PeopleTable,
    owner_id: Uuid,
    people: &[PersonRef],
) -> Result<(), RepositoryError> {
    sqlx::query(table.delete)
        .bind(owner_id)
        .execute(&mut *conn)
        .await?;
    let user_ids: Vec<Option<Uuid>> = people.iter().map(|p| p.user_id()).collect();
    let partner_ids: Vec<Option<Uuid>> = people.iter().map(|p| p.partner_id()).collect();
    sqlx::query(table.insert)
        .bind(owner_id)
        .bind(&user_ids)
        .bind(&partner_ids)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

struct PeopleTable {
    delete: &'static str,
    insert: &'static str,
}

const CARETAKERS: PeopleTable = PeopleTable {
    delete: "DELETE FROM tasks.sector_caretakers WHERE sector_id = $1",
    insert: "INSERT INTO tasks.sector_caretakers (sector_id, user_id, partner_id, position)
             SELECT $1, person.user_id, person.partner_id, person.ordinal - 1
             FROM unnest($2::uuid[], $3::uuid[]) WITH ORDINALITY
                  AS person(user_id, partner_id, ordinal)",
};

/// Inserts the responsibles not stored yet: each one is assigned now, by `assigned_by`, and one
/// without login has no `assigned_at`, so the task is never new to him.
async fn assign_responsibles(
    conn: &mut PgConnection,
    task: &Task,
    assigned_by: Option<Uuid>,
    assigned_at: DateTime<Utc>,
    without_login: &[Uuid],
) -> Result<(), RepositoryError> {
    let people = task.responsibles();
    let user_ids: Vec<Option<Uuid>> = people.iter().map(|p| p.user_id()).collect();
    let partner_ids: Vec<Option<Uuid>> = people.iter().map(|p| p.partner_id()).collect();
    sqlx::query(
        "INSERT INTO tasks.task_responsibles
           (task_id, user_id, partner_id, position, assigned_at, assigned_by)
         SELECT $1, person.user_id, person.partner_id, person.ordinal - 1,
                CASE WHEN person.partner_id = ANY($6) THEN NULL ELSE $4::timestamptz END, $5
         FROM unnest($2::uuid[], $3::uuid[]) WITH ORDINALITY
              AS person(user_id, partner_id, ordinal)
         WHERE NOT EXISTS (
           SELECT 1 FROM tasks.task_responsibles r
           WHERE r.task_id = $1
             AND (r.user_id = person.user_id OR r.partner_id = person.partner_id))",
    )
    .bind(task.id())
    .bind(&user_ids)
    .bind(&partner_ids)
    .bind(assigned_at)
    .bind(assigned_by)
    .bind(without_login)
    .execute(conn)
    .await?;
    Ok(())
}

/// Never rewrites who stays, so his notice is kept: a member who is now an employee (`linked`)
/// has his row changed in place, or dropped when the employee has one already.
async fn change_responsibles(
    conn: &mut PgConnection,
    task: &Task,
    assigned_by: Option<Uuid>,
    linked: &[(Uuid, Uuid)],
    without_login: &[Uuid],
) -> Result<(), RepositoryError> {
    let people = task.responsibles();
    let user_ids: Vec<Uuid> = people.iter().filter_map(|p| p.user_id()).collect();
    let partner_ids: Vec<Uuid> = people.iter().filter_map(|p| p.partner_id()).collect();
    let (linked_users, linked_partners): (Vec<Uuid>, Vec<Uuid>) = linked.iter().copied().unzip();
    sqlx::query(
        "DELETE FROM tasks.task_responsibles r
         WHERE r.task_id = $1
           AND (r.user_id = ANY($2) OR r.partner_id = ANY($3)) IS NOT TRUE
           AND NOT EXISTS (
             SELECT 1 FROM unnest($4::uuid[], $5::uuid[]) AS linked(user_id, partner_id)
             WHERE linked.user_id = r.user_id AND linked.partner_id = ANY($3)
               AND NOT EXISTS (
                 SELECT 1 FROM tasks.task_responsibles employee
                 WHERE employee.task_id = r.task_id
                   AND employee.partner_id = linked.partner_id))",
    )
    .bind(task.id())
    .bind(&user_ids)
    .bind(&partner_ids)
    .bind(&linked_users)
    .bind(&linked_partners)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE tasks.task_responsibles r
         SET user_id = NULL, partner_id = linked.partner_id
         FROM unnest($4::uuid[], $5::uuid[]) AS linked(user_id, partner_id)
         WHERE r.task_id = $1 AND r.user_id = linked.user_id
           AND linked.partner_id = ANY($3) AND r.user_id <> ALL($2)",
    )
    .bind(task.id())
    .bind(&user_ids)
    .bind(&partner_ids)
    .bind(&linked_users)
    .bind(&linked_partners)
    .execute(&mut *conn)
    .await?;
    let ordered: Vec<Uuid> = people.iter().map(|p| p.id()).collect();
    sqlx::query(
        "UPDATE tasks.task_responsibles r
         SET position = person.ordinal - 1
         FROM unnest($2::uuid[]) WITH ORDINALITY AS person(id, ordinal)
         WHERE r.task_id = $1 AND COALESCE(r.user_id, r.partner_id) = person.id
           AND r.position <> person.ordinal - 1",
    )
    .bind(task.id())
    .bind(&ordered)
    .execute(&mut *conn)
    .await?;
    assign_responsibles(conn, task, assigned_by, Utc::now(), without_login).await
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
                    deleted_at, version)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(sector.id())
            .bind(sector.company_id())
            .bind(sector.area_id())
            .bind(sector.name())
            .bind(sector.what_to_look_at())
            .bind(sector.frequency_days())
            .bind(sector.created_at())
            .bind(sector.deleted_at())
            .bind(sector.version())
            .execute(&mut *conn)
            .await?;
        }
        Stored::Changed(_) => {
            let updated = sqlx::query(
                "UPDATE tasks.sectors
                 SET area_id = $4, name = $5, what_to_look_at = $6, frequency_days = $7,
                     deleted_at = $8, version = version + 1
                 WHERE id = $1 AND company_id = $2 AND version = $3",
            )
            .bind(sector.id())
            .bind(sector.company_id())
            .bind(sector.version())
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
    write_people(conn, &CARETAKERS, sector.id(), sector.caretakers()).await
}

/// The table's `record_of` knows inspections and tasks, so one on a routine's run is stored as an
/// inspection, and its run in `routine_run_observations`.
async fn write_observation(
    conn: &mut PgConnection,
    change: &Stored<Observation>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(observation) => {
            let run_id = observation.record_of().run_id();
            let record_of = match run_id {
                Some(_) => RecordOf::Inspection,
                None => observation.record_of(),
            };
            sqlx::query(
                "INSERT INTO tasks.observations
                   (id, company_id, date, record_of, record_of_id, sector_id, point, text,
                    situation, author_id, version, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
            )
            .bind(observation.id())
            .bind(observation.company_id())
            .bind(observation.date())
            .bind(record_of.kind())
            .bind(record_of.id())
            .bind(observation.sector_id())
            .bind(observation.point())
            .bind(observation.text())
            .bind(observation.situation().as_str())
            .bind(observation.author_id())
            .bind(observation.version())
            .bind(observation.created_at())
            .execute(&mut *conn)
            .await?;
            if let Some(run_id) = run_id {
                sqlx::query(
                    "INSERT INTO tasks.routine_run_observations (observation_id, run_id)
                     VALUES ($1, $2)",
                )
                .bind(observation.id())
                .bind(run_id)
                .execute(&mut *conn)
                .await?;
            }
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

async fn take_number(conn: &mut PgConnection, company_id: Uuid) -> Result<i64, RepositoryError> {
    let number = sqlx::query_scalar(
        "INSERT INTO tasks.task_sequences AS sequence (company_id, last_number)
         VALUES ($1, 1)
         ON CONFLICT (company_id) DO UPDATE SET last_number = sequence.last_number + 1
         RETURNING last_number",
    )
    .bind(company_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(number)
}

/// An event from `done` to `done` is a conclusion older than the events: it is skipped when an
/// event already tells a conclusion of the task, whose row this transaction has locked.
async fn insert_event(conn: &mut PgConnection, event: &TaskEvent) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO tasks.task_events
           (id, company_id, task_id, from_status, to_status, changed_by, changed_at)
         SELECT $1, $2, $3, $4, $5, $6, $7
         WHERE $4::text IS DISTINCT FROM $5::text OR NOT EXISTS (
           SELECT 1 FROM tasks.task_events
           WHERE company_id = $2 AND task_id = $3 AND to_status = 'done')",
    )
    .bind(event.id)
    .bind(event.company_id)
    .bind(event.task_id)
    .bind(event.from.map(|status| status.as_str()))
    .bind(event.to.as_str())
    .bind(event.changed_by)
    .bind(event.changed_at)
    .execute(conn)
    .await?;
    Ok(())
}

async fn insert_task(
    conn: &mut PgConnection,
    new: TaskToNumber,
    without_login: &[Uuid],
) -> Result<ActionPerformed, RepositoryError> {
    let number = take_number(conn, new.task.company_id()).await?;
    let (task, action) = new.numbered(number);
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
    let created_by = match action.actor {
        CallerKind::User(user_id) => Some(user_id),
        _ => None,
    };
    assign_responsibles(conn, &task, created_by, task.created_at(), without_login).await?;
    insert_event(conn, &TaskEvent::created(&task, created_by)).await?;
    Ok(action)
}

async fn update_task(
    conn: &mut PgConnection,
    task: &Task,
    assigned_by: Option<Uuid>,
    linked: &[(Uuid, Uuid)],
    without_login: &[Uuid],
) -> Result<(), RepositoryError> {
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
    change_responsibles(conn, task, assigned_by, linked, without_login).await
}

const ROUTINE_RESPONSIBLES: PeopleTable = PeopleTable {
    delete: "DELETE FROM tasks.routine_responsibles WHERE routine_id = $1",
    insert: "INSERT INTO tasks.routine_responsibles (routine_id, user_id, partner_id, position)
             SELECT $1, person.user_id, person.partner_id, person.ordinal - 1
             FROM unnest($2::uuid[], $3::uuid[]) WITH ORDINALITY
                  AS person(user_id, partner_id, ordinal)",
};

async fn require_active_place(
    conn: &mut PgConnection,
    routine: &Routine,
) -> Result<(), RepositoryError> {
    require_active_area(conn, routine.company_id(), routine.area_id()).await?;
    let Some(sector_id) = routine.sector_id() else {
        return Ok(());
    };
    let active: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM tasks.sectors
         WHERE id = $1 AND company_id = $2 AND area_id = $3 AND deleted_at IS NULL FOR SHARE",
    )
    .bind(sector_id)
    .bind(routine.company_id())
    .bind(routine.area_id())
    .fetch_optional(&mut *conn)
    .await?;
    active.map(|_| ()).ok_or_else(|| conflict("sectors_active"))
}

/// The company's registrations wait for one another until the end of the transaction, so two at
/// once don't both take the last place.
async fn require_place_for_one(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("tasks.routines.company:{company_id}"))
        .execute(&mut *conn)
        .await?;
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks.routines WHERE company_id = $1 AND deleted_at IS NULL",
    )
    .bind(company_id)
    .fetch_one(conn)
    .await?;
    if active >= MAX_ACTIVE_ROUTINES {
        return Err(conflict(ROUTINE_LIMIT_CONFLICT));
    }
    Ok(())
}

/// A place is checked when it is chosen: a routine keeps an area or a sector removed since. Its
/// removal is written by `remove_routine`.
async fn write_routine(
    conn: &mut PgConnection,
    change: &Stored<Routine>,
) -> Result<(), RepositoryError> {
    let routine = change.entity();
    let recurrence = routine.recurrence();
    let weekdays = Some(recurrence.weekdays()).filter(|weekdays| !weekdays.is_empty());
    match change {
        Stored::New(_) => {
            require_place_for_one(conn, routine.company_id()).await?;
            require_active_place(conn, routine).await?;
            sqlx::query(
                "INSERT INTO tasks.routines
                   (id, company_id, title, area_id, sector_id, recurrence, every_days, weekdays,
                    start_date, applies_from, version, created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8::integer[]::smallint[], $9, $10, $11, $12,
                         $13)",
            )
            .bind(routine.id())
            .bind(routine.company_id())
            .bind(routine.title())
            .bind(routine.area_id())
            .bind(routine.sector_id())
            .bind(recurrence.kind().as_str())
            .bind(recurrence.every_days())
            .bind(weekdays)
            .bind(routine.start_date())
            .bind(routine.applies_from())
            .bind(routine.version())
            .bind(routine.created_at())
            .bind(routine.deleted_at())
            .execute(&mut *conn)
            .await?;
        }
        Stored::Changed(_) => {
            let place: Option<(Uuid, Option<Uuid>)> = sqlx::query_as(
                "SELECT area_id, sector_id FROM tasks.routines
                 WHERE id = $1 AND company_id = $2 AND version = $3 FOR UPDATE",
            )
            .bind(routine.id())
            .bind(routine.company_id())
            .bind(routine.version())
            .fetch_optional(&mut *conn)
            .await?;
            let place = place.ok_or_else(|| conflict("routines"))?;
            if place != (routine.area_id(), routine.sector_id()) {
                require_active_place(conn, routine).await?;
            }
            sqlx::query(
                "UPDATE tasks.routines
                 SET title = $2, area_id = $3, sector_id = $4, recurrence = $5, every_days = $6,
                     weekdays = $7::integer[]::smallint[], start_date = $8, applies_from = $9,
                     version = version + 1
                 WHERE id = $1",
            )
            .bind(routine.id())
            .bind(routine.title())
            .bind(routine.area_id())
            .bind(routine.sector_id())
            .bind(recurrence.kind().as_str())
            .bind(recurrence.every_days())
            .bind(weekdays)
            .bind(routine.start_date())
            .bind(routine.applies_from())
            .execute(&mut *conn)
            .await?;
        }
    }
    write_people(
        conn,
        &ROUTINE_RESPONSIBLES,
        routine.id(),
        routine.responsibles(),
    )
    .await?;
    sqlx::query("DELETE FROM tasks.routine_items WHERE routine_id = $1")
        .bind(routine.id())
        .execute(&mut *conn)
        .await?;
    let ids: Vec<Uuid> = routine.items().iter().map(|item| item.id).collect();
    let texts: Vec<&str> = routine.items().iter().map(|i| i.text.as_str()).collect();
    sqlx::query(
        "INSERT INTO tasks.routine_items (id, routine_id, position, text)
         SELECT item.id, $1, item.ordinal - 1, item.text
         FROM unnest($2::uuid[], $3::text[]) WITH ORDINALITY AS item(id, text, ordinal)",
    )
    .bind(routine.id())
    .bind(&ids)
    .bind(&texts)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Only the runs whose day isn't made yet, of routines not removed; the people and the items
/// follow the runs that were written. Each routine is locked before its run is written, the order
/// of `write_routine`, so the job and a change of the same routine wait for each other.
async fn insert_runs(conn: &mut PgConnection, runs: &[RoutineRun]) -> Result<(), RepositoryError> {
    if runs.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO tasks.routine_runs
           (id, company_id, routine_id, day, title, area_id, sector_id, status, created_at)
         SELECT run.id, run.company_id, run.routine_id, run.day, run.title, run.area_id,
                run.sector_id, 'pending', run.created_at
         FROM unnest($1::uuid[], $2::uuid[], $3::uuid[], $4::date[], $5::text[], $6::uuid[],
                     $7::uuid[], $8::timestamptz[])
              AS run(id, company_id, routine_id, day, title, area_id, sector_id, created_at)
         JOIN tasks.routines r
           ON r.id = run.routine_id AND r.company_id = run.company_id AND r.deleted_at IS NULL
         ORDER BY run.routine_id, run.day
         FOR KEY SHARE OF r
         ON CONFLICT (routine_id, day) DO NOTHING",
    )
    .bind(runs.iter().map(|run| run.id).collect::<Vec<_>>())
    .bind(runs.iter().map(|run| run.company_id).collect::<Vec<_>>())
    .bind(runs.iter().map(|run| run.routine_id).collect::<Vec<_>>())
    .bind(runs.iter().map(|run| run.day).collect::<Vec<_>>())
    .bind(
        runs.iter()
            .map(|run| run.title.as_str())
            .collect::<Vec<_>>(),
    )
    .bind(runs.iter().map(|run| run.area_id).collect::<Vec<_>>())
    .bind(runs.iter().map(|run| run.sector_id).collect::<Vec<_>>())
    .bind(runs.iter().map(|run| run.created_at).collect::<Vec<_>>())
    .execute(&mut *conn)
    .await?;

    let people: Vec<(Uuid, PersonRef, i16)> = runs
        .iter()
        .flat_map(|run| {
            run.responsibles
                .iter()
                .zip(0_i16..)
                .map(|(person, position)| (run.id, *person, position))
        })
        .collect();
    sqlx::query(
        "INSERT INTO tasks.routine_run_responsibles (run_id, user_id, partner_id, position)
         SELECT person.run_id, person.user_id, person.partner_id, person.position
         FROM unnest($1::uuid[], $2::uuid[], $3::uuid[], $4::smallint[])
              AS person(run_id, user_id, partner_id, position)
         JOIN tasks.routine_runs run ON run.id = person.run_id",
    )
    .bind(people.iter().map(|(id, _, _)| *id).collect::<Vec<_>>())
    .bind(
        people
            .iter()
            .map(|(_, person, _)| person.user_id())
            .collect::<Vec<_>>(),
    )
    .bind(
        people
            .iter()
            .map(|(_, person, _)| person.partner_id())
            .collect::<Vec<_>>(),
    )
    .bind(
        people
            .iter()
            .map(|(_, _, position)| *position)
            .collect::<Vec<_>>(),
    )
    .execute(&mut *conn)
    .await?;

    let items: Vec<(Uuid, &RunItem, i16)> = runs
        .iter()
        .flat_map(|run| {
            run.items
                .iter()
                .zip(0_i16..)
                .map(|(item, position)| (run.id, item, position))
        })
        .collect();
    sqlx::query(
        "INSERT INTO tasks.routine_run_items (run_id, item_id, text, position)
         SELECT item.run_id, item.item_id, item.text, item.position
         FROM unnest($1::uuid[], $2::uuid[], $3::text[], $4::smallint[])
              AS item(run_id, item_id, text, position)
         JOIN tasks.routine_runs run ON run.id = item.run_id",
    )
    .bind(items.iter().map(|(id, _, _)| *id).collect::<Vec<_>>())
    .bind(
        items
            .iter()
            .map(|(_, item, _)| item.item_id)
            .collect::<Vec<_>>(),
    )
    .bind(
        items
            .iter()
            .map(|(_, item, _)| item.text.as_str())
            .collect::<Vec<_>>(),
    )
    .bind(
        items
            .iter()
            .map(|(_, _, position)| *position)
            .collect::<Vec<_>>(),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// After `insert_runs`, which makes no run of a removed routine.
async fn remove_routine(conn: &mut PgConnection, routine: &Routine) -> Result<(), RepositoryError> {
    let Some(deleted_at) = routine.deleted_at() else {
        return Ok(());
    };
    sqlx::query("UPDATE tasks.routines SET deleted_at = $2 WHERE id = $1")
        .bind(routine.id())
        .bind(deleted_at)
        .execute(conn)
        .await?;
    Ok(())
}

async fn conclude_run(conn: &mut PgConnection, run: &RoutineRun) -> Result<(), RepositoryError> {
    let updated = sqlx::query(
        "UPDATE tasks.routine_runs
         SET status = 'done', concluded_by = $4, concluded_at = $5, version = version + 1
         WHERE id = $1 AND company_id = $2 AND version = $3",
    )
    .bind(run.id)
    .bind(run.company_id)
    .bind(run.version)
    .bind(run.conclusion.map(|conclusion| conclusion.by))
    .bind(run.conclusion.map(|conclusion| conclusion.at))
    .execute(&mut *conn)
    .await?;
    expect_one(updated.rows_affected(), "routine_runs")?;
    let checked: Vec<Uuid> = run
        .items
        .iter()
        .filter(|item| item.checked)
        .map(|item| item.item_id)
        .collect();
    sqlx::query(
        "UPDATE tasks.routine_run_items SET checked = true
         WHERE run_id = $1 AND item_id = ANY($2)",
    )
    .bind(run.id)
    .bind(&checked)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[async_trait]
impl UnitOfWork for PgUnitOfWork {
    async fn saved_by(
        &self,
        attempt: &Attempt,
    ) -> Result<Option<idempotency::Stored>, RepositoryError> {
        write_idempotency::find(&self.pool, attempt).await
    }

    async fn commit(&self, changes: Changes) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some((attempt, id)) = &changes.attempt {
            idempotency::claim(&mut tx, WRITE_IDEMPOTENCY, attempt, *id).await?;
        }
        for change in &changes.areas {
            write_area(&mut tx, change).await?;
        }
        for change in &changes.sectors {
            write_sector(&mut tx, change).await?;
        }
        for change in &changes.observations {
            write_observation(&mut tx, change).await?;
        }
        let mut actions = changes.actions;
        for new in changes.new_tasks {
            actions.push(insert_task(&mut tx, new, &changes.without_login).await?);
        }
        for task in &changes.tasks {
            update_task(
                &mut tx,
                task,
                changes.assigned_by,
                &changes.linked,
                &changes.without_login,
            )
            .await?;
        }
        for event in &changes.task_events {
            insert_event(&mut tx, event).await?;
        }
        for change in &changes.routines {
            write_routine(&mut tx, change).await?;
        }
        insert_runs(&mut tx, &changes.new_runs).await?;
        for change in &changes.routines {
            remove_routine(&mut tx, change.entity()).await?;
        }
        for run in &changes.runs {
            conclude_run(&mut tx, run).await?;
        }
        for action in &actions {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
