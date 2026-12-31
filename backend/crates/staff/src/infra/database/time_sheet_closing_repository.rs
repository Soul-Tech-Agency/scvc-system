use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{absence_repository, conflict, corrupt, lock_employee, work_schedule_repository};
use crate::application::repositories::traits::time_punch_repository::OWN_CHANGES_MAX;
use crate::application::repositories::traits::time_sheet_closing_repository::{
    SheetRead, TimeSheetClosingRepository,
};
use crate::enterprise::entities::time_sheet_closing::{TimeSheetClosing, TimeSheetClosingRecord};
use crate::enterprise::value_objects::month::Month;

macro_rules! select_closings {
    () => {
        "SELECT id, company_id, employee_id, month, signed_on, closed_by, created_at, reopened_at,
                reopened_by, reopen_reason
         FROM staff.time_sheet_closings"
    };
}

#[derive(sqlx::FromRow)]
struct ClosingRow {
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    month: NaiveDate,
    signed_on: NaiveDate,
    closed_by: Uuid,
    created_at: DateTime<Utc>,
    reopened_at: Option<DateTime<Utc>>,
    reopened_by: Option<Uuid>,
    reopen_reason: Option<String>,
}

impl ClosingRow {
    fn into_closing(self) -> Result<TimeSheetClosing, RepositoryError> {
        TimeSheetClosing::restore(TimeSheetClosingRecord {
            id: self.id,
            company_id: self.company_id,
            employee_id: self.employee_id,
            month: self.month,
            signed_on: self.signed_on,
            closed_by: self.closed_by,
            created_at: self.created_at,
            reopened_at: self.reopened_at,
            reopened_by: self.reopened_by,
            reopen_reason: self.reopen_reason,
        })
        .map_err(corrupt)
    }
}

pub struct PgTimeSheetClosingRepository {
    pool: PgPool,
}

impl PgTimeSheetClosingRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

async fn sheet_read(
    conn: &mut PgConnection,
    company_id: Uuid,
    employee_id: Uuid,
) -> Result<SheetRead, RepositoryError> {
    let (employee_version, punches, punch_versions) = sqlx::query_as(
        "SELECT (SELECT version FROM staff.employees WHERE id = $2 AND company_id = $1),
                count(*), COALESCE(sum(version), 0)::bigint
         FROM staff.time_punches
         WHERE company_id = $1 AND employee_id = $2",
    )
    .bind(company_id)
    .bind(employee_id)
    .fetch_one(&mut *conn)
    .await?;
    let ids = [employee_id];
    Ok(SheetRead {
        employee_version,
        punches,
        punch_versions,
        schedules: work_schedule_repository::of_employees(&mut *conn, company_id, &ids).await?,
        absences: absence_repository::of_employees(&mut *conn, company_id, &ids).await?,
    })
}

#[async_trait]
impl TimeSheetClosingRepository for PgTimeSheetClosingRepository {
    async fn open_of(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<Vec<TimeSheetClosing>, RepositoryError> {
        sqlx::query_as::<_, ClosingRow>(concat!(
            select_closings!(),
            " WHERE company_id = $1 AND employee_id = ANY($2) AND reopened_at IS NULL
              ORDER BY employee_id, month"
        ))
        .bind(company_id)
        .bind(employee_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ClosingRow::into_closing)
        .collect()
    }

    async fn find_open(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        month: Month,
    ) -> Result<Option<TimeSheetClosing>, RepositoryError> {
        sqlx::query_as::<_, ClosingRow>(concat!(
            select_closings!(),
            " WHERE company_id = $1 AND employee_id = $2 AND month = $3 AND reopened_at IS NULL"
        ))
        .bind(company_id)
        .bind(employee_id)
        .bind(month.first_day())
        .fetch_optional(&self.pool)
        .await?
        .map(ClosingRow::into_closing)
        .transpose()
    }

    async fn own_closings(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<TimeSheetClosing>, RepositoryError> {
        sqlx::query_as::<_, ClosingRow>(concat!(
            select_closings!(),
            " WHERE company_id = $1 AND created_at >= $2
                AND EXISTS (SELECT 1 FROM staff.employees e
                            WHERE e.id = time_sheet_closings.employee_id AND e.company_id = $1
                              AND e.user_id = time_sheet_closings.closed_by)
              ORDER BY created_at DESC, id DESC
              LIMIT $3"
        ))
        .bind(company_id)
        .bind(since)
        .bind(OWN_CHANGES_MAX as i64)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ClosingRow::into_closing)
        .collect()
    }

    async fn sheet_read(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<SheetRead, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        sheet_read(&mut conn, company_id, employee_id).await
    }

    async fn register(
        &self,
        closing: &TimeSheetClosing,
        read: SheetRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_employee(&mut tx, closing.company_id(), closing.employee_id()).await?;
        if sheet_read(&mut tx, closing.company_id(), closing.employee_id()).await? != read {
            return Err(conflict("staff.time_sheet_closings"));
        }
        sqlx::query(
            "INSERT INTO staff.time_sheet_closings
               (id, company_id, employee_id, month, signed_on, closed_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(closing.id())
        .bind(closing.company_id())
        .bind(closing.employee_id())
        .bind(closing.month().first_day())
        .bind(closing.signed_on())
        .bind(closing.closed_by())
        .bind(closing.created_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        closing: &TimeSheetClosing,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let reopening = closing
            .reopening()
            .ok_or_else(|| conflict("staff.time_sheet_closings"))?;
        let mut tx = self.pool.begin().await?;
        lock_employee(&mut tx, closing.company_id(), closing.employee_id()).await?;
        let updated = sqlx::query(
            "UPDATE staff.time_sheet_closings
             SET reopened_at = $3, reopened_by = $4, reopen_reason = $5
             WHERE id = $1 AND company_id = $2 AND reopened_at IS NULL",
        )
        .bind(closing.id())
        .bind(closing.company_id())
        .bind(reopening.at)
        .bind(reopening.by)
        .bind(&reopening.reason)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(conflict("staff.time_sheet_closings"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::application::repositories::traits::absence_repository::AbsenceRepository;
    use crate::application::repositories::traits::employee_repository::EmployeeRepository;
    use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
    use crate::application::repositories::traits::work_schedule_repository::{
        ExpectedHoursRead, WorkScheduleRepository,
    };
    use crate::application::usecases::fixtures::{FULL_WEEK, World, at, date};
    use crate::enterprise::entities::time_sheet_closing::NewClosing;
    use crate::infra::database::absence_repository::PgAbsenceRepository;
    use crate::infra::database::employee_repository::PgEmployeeRepository;
    use crate::infra::database::testing::{action, migrate};
    use crate::infra::database::work_schedule_repository::PgWorkScheduleRepository;

    const NO_PUNCHES: SheetRead = SheetRead {
        employee_version: Some(1),
        punches: 0,
        punch_versions: 0,
        schedules: Vec::new(),
        absences: Vec::new(),
    };

    fn october(world: &World) -> TimeSheetClosing {
        TimeSheetClosing::new(
            NewClosing {
                company_id: world.company_id,
                employee_id: world.jose.id(),
                month: Month::parse("2026-10").unwrap(),
                signed_on: Some(date("2026-11-03")),
                closed_by: world.manager_user,
            },
            date("2026-11-03"),
        )
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_closing_is_refused_when_a_punch_was_recorded_after_the_sheet_was_read(pool: PgPool) {
        migrate(&pool).await;
        let world = World::new();
        PgEmployeeRepository::new(pool.clone())
            .register(&world.jose, &action(world.jose.id()))
            .await
            .unwrap();
        let closing = october(&world);
        let punch = crate::enterprise::entities::time_punch::TimePunch::restore(
            crate::enterprise::entities::time_punch::TimePunchRecord {
                id: Uuid::now_v7(),
                company_id: world.company_id,
                employee_id: world.jose.id(),
                punched_at: closing.created_at(),
                origin: crate::enterprise::value_objects::punch_origin::PunchOrigin::Employee,
                disregarded: false,
                choice: None,
                version: 1,
                created_at: closing.created_at(),
            },
        )
        .unwrap();
        crate::infra::database::time_punch_repository::PgTimePunchRepository::new(pool.clone())
            .register(&punch, None, Some(&[][..]), None, &action(punch.id()))
            .await
            .unwrap();
        let repository = PgTimeSheetClosingRepository::new(pool.clone());
        let read = repository
            .sheet_read(world.company_id, world.jose.id())
            .await
            .unwrap();

        let refused = repository
            .register(&closing, NO_PUNCHES, &action(closing.id()))
            .await;
        let accepted = repository
            .register(&closing, read, &action(closing.id()))
            .await;

        assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
        assert!(accepted.is_ok());
    }

    #[sqlx::test(migrations = false)]
    async fn a_closing_is_refused_when_a_schedule_an_absence_or_his_record_was_saved_meanwhile(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let world = World::new();
        let jose = &world.jose;
        let employees = PgEmployeeRepository::new(pool.clone());
        employees.register(jose, &action(jose.id())).await.unwrap();
        let closing = october(&world);
        let closings = PgTimeSheetClosingRepository::new(pool.clone());
        let read = async || {
            closings
                .sheet_read(world.company_id, jose.id())
                .await
                .unwrap()
        };
        let nothing = ExpectedHoursRead {
            employee_version: jose.version(),
            ..ExpectedHoursRead::default()
        };
        let empty = read().await;
        let schedule = world.schedule(jose, "2026-10-01", FULL_WEEK);
        PgWorkScheduleRepository::new(pool.clone())
            .save(&schedule, world.manager_user, &nothing, &action(jose.id()))
            .await
            .unwrap();
        let scheduled = read().await;
        let expected = ExpectedHoursRead {
            schedules: vec![schedule],
            ..nothing
        };
        PgAbsenceRepository::new(pool.clone())
            .register(
                &world.absence(jose, "vacation", "2026-10-19", "2026-10-30"),
                world.manager_user,
                &expected,
                &action(jose.id()),
            )
            .await
            .unwrap();

        let absent = read().await;
        let mut ended = jose.clone();
        ended.change_termination(Some(date("2026-10-30")));
        employees.save(&ended, &action(jose.id())).await.unwrap();

        for before in [empty, scheduled, absent] {
            let refused = closings
                .register(&closing, before, &action(closing.id()))
                .await;
            assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
        }
        let now = read().await;
        let accepted = closings
            .register(&closing, now, &action(closing.id()))
            .await;
        assert!(accepted.is_ok());
    }

    /// The adjustment takes its time first and commits after the closing read the sheet: the lock
    /// puts one after the other, and the second is refused, whichever it is.
    #[sqlx::test(migrations = false)]
    async fn an_adjustment_and_a_closing_at_the_same_instant_never_both_stand(pool: PgPool) {
        use crate::enterprise::entities::time_punch::TimePunch;
        use crate::enterprise::entities::time_punch_adjustment::{Adjustment, TimePunchAdjustment};
        use crate::enterprise::value_objects::punch_origin::PunchOrigin;
        use crate::infra::database::time_punch_repository::PgTimePunchRepository;

        migrate(&pool).await;
        let world = World::new();
        let employees = PgEmployeeRepository::new(pool.clone());
        let punches = PgTimePunchRepository::new(pool.clone());
        let closings = PgTimeSheetClosingRepository::new(pool.clone());
        for (employee, closing_first) in [(&world.jose, false), (&world.maria, true)] {
            employees
                .register(employee, &action(employee.id()))
                .await
                .unwrap();
            let mut saida = TimePunch::new(
                employee,
                PunchOrigin::Employee,
                None,
                at(date("2026-10-16"), "17:30"),
            )
            .unwrap();
            punches
                .register(&saida, None, Some(&[][..]), None, &action(saida.id()))
                .await
                .unwrap();
            saida.disregard().unwrap();
            let adjustment = TimePunchAdjustment::new(
                &saida,
                Adjustment::Disregard,
                Some("Duplicada"),
                world.manager_user,
            )
            .unwrap();
            let closing = TimeSheetClosing::new(
                NewClosing {
                    company_id: world.company_id,
                    employee_id: employee.id(),
                    month: Month::parse("2026-10").unwrap(),
                    signed_on: Some(date("2026-11-03")),
                    closed_by: world.manager_user,
                },
                date("2026-11-03"),
            )
            .unwrap();
            assert!(adjustment.created_at() <= closing.created_at());
            let read = closings
                .sheet_read(world.company_id, employee.id())
                .await
                .unwrap();
            let adjust_action = action(saida.id());
            let close_action = action(closing.id());
            let adjust = punches.save(&saida, Some(&adjustment), &[], &adjust_action);
            let close = closings.register(&closing, read, &close_action);

            let (first, second) = if closing_first {
                (close.await, adjust.await)
            } else {
                (adjust.await, close.await)
            };

            assert!(first.is_ok());
            assert!(matches!(second, Err(RepositoryError::Conflict(_))));
        }
    }

    #[sqlx::test(migrations = false)]
    async fn own_closings_are_only_those_the_employees_own_user_made(pool: PgPool) {
        migrate(&pool).await;
        let world = World::new();
        let repository = PgTimeSheetClosingRepository::new(pool.clone());
        for (employee, by) in [
            (&world.jose, world.jose_user),
            (&world.maria, world.manager_user),
        ] {
            PgEmployeeRepository::new(pool.clone())
                .register(employee, &action(employee.id()))
                .await
                .unwrap();
            let closing = TimeSheetClosing::restore(TimeSheetClosingRecord {
                id: Uuid::now_v7(),
                company_id: world.company_id,
                employee_id: employee.id(),
                month: date("2026-10-01"),
                signed_on: date("2026-11-03"),
                closed_by: by,
                created_at: at(date("2026-11-03"), "10:00"),
                reopened_at: None,
                reopened_by: None,
                reopen_reason: None,
            })
            .unwrap();
            repository
                .register(&closing, NO_PUNCHES, &action(closing.id()))
                .await
                .unwrap();
        }
        let since = at(date("2026-11-03"), "09:00");

        let own = repository
            .own_closings(world.company_id, since)
            .await
            .unwrap();
        let later = repository
            .own_closings(world.company_id, at(date("2026-11-04"), "09:00"))
            .await
            .unwrap();
        let elsewhere = repository
            .own_closings(Uuid::now_v7(), since)
            .await
            .unwrap();

        assert_eq!(own.len(), 1);
        assert_eq!(own[0].employee_id(), world.jose.id());
        assert!(later.is_empty());
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_punch_of_another_company_does_not_block_the_closing(pool: PgPool) {
        migrate(&pool).await;
        let world = World::new();
        PgEmployeeRepository::new(pool.clone())
            .register(&world.jose, &action(world.jose.id()))
            .await
            .unwrap();
        let closing = october(&world);
        sqlx::query(
            "INSERT INTO staff.time_punches
               (id, company_id, employee_id, punched_at, origin, version, created_at)
             VALUES ($1, $2, $3, $4, 'employee', 1, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(world.jose.id())
        .bind(closing.created_at())
        .execute(&pool)
        .await
        .unwrap();

        let result = PgTimeSheetClosingRepository::new(pool.clone())
            .register(&closing, NO_PUNCHES, &action(closing.id()))
            .await;

        assert!(result.is_ok());
    }

    #[sqlx::test(migrations = false)]
    async fn a_closing_of_another_company_does_not_count_for_the_punch(pool: PgPool) {
        migrate(&pool).await;
        let world = World::new();
        PgEmployeeRepository::new(pool.clone())
            .register(&world.jose, &action(world.jose.id()))
            .await
            .unwrap();
        let closing = october(&world);
        sqlx::query(
            "INSERT INTO staff.time_sheet_closings
               (id, company_id, employee_id, month, signed_on, closed_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(world.jose.id())
        .bind(closing.month().first_day())
        .bind(closing.signed_on())
        .bind(closing.closed_by())
        .bind(closing.created_at())
        .execute(&pool)
        .await
        .unwrap();
        let punch = crate::enterprise::entities::time_punch::TimePunch::restore(
            crate::enterprise::entities::time_punch::TimePunchRecord {
                id: Uuid::now_v7(),
                company_id: world.company_id,
                employee_id: world.jose.id(),
                punched_at: closing.created_at(),
                origin: crate::enterprise::value_objects::punch_origin::PunchOrigin::Employee,
                disregarded: false,
                choice: None,
                version: 1,
                created_at: closing.created_at(),
            },
        )
        .unwrap();

        let result =
            crate::infra::database::time_punch_repository::PgTimePunchRepository::new(pool.clone())
                .register(&punch, None, Some(&[][..]), None, &action(punch.id()))
                .await;

        assert!(result.is_ok());
    }

    #[sqlx::test(migrations = false)]
    async fn one_open_closing_per_month_and_a_reopened_one_frees_it(pool: PgPool) {
        migrate(&pool).await;
        let world = World::new();
        PgEmployeeRepository::new(pool.clone())
            .register(&world.jose, &action(world.jose.id()))
            .await
            .unwrap();
        let repository = PgTimeSheetClosingRepository::new(pool.clone());
        let mut first = october(&world);
        repository
            .register(&first, NO_PUNCHES, &action(first.id()))
            .await
            .unwrap();

        let twice = repository
            .register(&october(&world), NO_PUNCHES, &action(Uuid::now_v7()))
            .await;
        let found = repository
            .find_open(
                world.company_id,
                world.jose.id(),
                Month::parse("2026-10").unwrap(),
            )
            .await
            .unwrap()
            .unwrap();
        first
            .reopen(world.manager_user, Some("Faltou uma saída"))
            .unwrap();
        repository.save(&first, &action(first.id())).await.unwrap();
        let again = repository.save(&first, &action(first.id())).await;
        let reclosed = october(&world);
        repository
            .register(&reclosed, NO_PUNCHES, &action(reclosed.id()))
            .await
            .unwrap();
        let open = repository
            .open_of(world.company_id, &[world.jose.id()])
            .await
            .unwrap();

        assert!(matches!(twice, Err(RepositoryError::Conflict(_))));
        assert_eq!(found.id(), first.id());
        assert!(matches!(again, Err(RepositoryError::Conflict(_))));
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].id(), reclosed.id());
    }

    #[sqlx::test(migrations = false)]
    async fn closings_are_read_by_company_and_employee_in_month_order(pool: PgPool) {
        migrate(&pool).await;
        let world = World::new();
        let employees = PgEmployeeRepository::new(pool.clone());
        for employee in [&world.jose, &world.maria] {
            employees
                .register(employee, &action(employee.id()))
                .await
                .unwrap();
        }
        let repository = PgTimeSheetClosingRepository::new(pool.clone());
        let closing = |employee_id: Uuid, month: &str| {
            TimeSheetClosing::new(
                NewClosing {
                    company_id: world.company_id,
                    employee_id,
                    month: Month::parse(month).unwrap(),
                    signed_on: Some(date("2026-11-03")),
                    closed_by: world.manager_user,
                },
                date("2026-11-03"),
            )
            .unwrap()
        };
        let september = closing(world.jose.id(), "2026-09");
        let october = closing(world.jose.id(), "2026-10");
        let others = closing(world.maria.id(), "2026-10");
        for closing in [&october, &september, &others] {
            repository
                .register(closing, NO_PUNCHES, &action(closing.id()))
                .await
                .unwrap();
        }

        let jose_closings = repository
            .open_of(world.company_id, &[world.jose.id()])
            .await
            .unwrap();
        let both = repository
            .open_of(world.company_id, &[world.jose.id(), world.maria.id()])
            .await
            .unwrap();
        let elsewhere = repository
            .open_of(Uuid::now_v7(), &[world.jose.id()])
            .await
            .unwrap();
        let hidden = repository
            .find_open(
                Uuid::now_v7(),
                world.jose.id(),
                Month::parse("2026-10").unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(
            jose_closings
                .iter()
                .map(TimeSheetClosing::id)
                .collect::<Vec<_>>(),
            [september.id(), october.id()]
        );
        assert_eq!(both.len(), 3);
        assert!(elsewhere.is_empty());
        assert!(hidden.is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn a_closing_of_a_removed_employee_is_refused(pool: PgPool) {
        migrate(&pool).await;
        let world = World::new();
        let employees = PgEmployeeRepository::new(pool.clone());
        let mut jose = world.jose.clone();
        employees.register(&jose, &action(jose.id())).await.unwrap();
        jose.remove();
        employees.save(&jose, &action(jose.id())).await.unwrap();

        let result = PgTimeSheetClosingRepository::new(pool.clone())
            .register(&october(&world), NO_PUNCHES, &action(Uuid::now_v7()))
            .await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    }
}
