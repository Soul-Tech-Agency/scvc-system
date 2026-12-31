use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, UseCaseError, outbox};
use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use super::{
    absence_repository, check_closed_months, closed_months, conflict, corrupt, lock_employee,
};
use crate::application::repositories::traits::time_punch_repository::OWN_CHANGES_MAX;
use crate::application::repositories::traits::work_schedule_repository::{
    ExpectedHoursRead, OwnExpectedChange, WorkScheduleRepository,
};
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::work_schedule::WorkSchedule;
use crate::enterprise::value_objects::expected_hours;

pub struct PgWorkScheduleRepository {
    pool: PgPool,
}

impl PgWorkScheduleRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

pub(super) async fn of_employees(
    executor: impl PgExecutor<'_>,
    company_id: Uuid,
    employee_ids: &[Uuid],
) -> Result<Vec<WorkSchedule>, RepositoryError> {
    sqlx::query_as::<_, (Uuid, NaiveDate, Vec<i32>, DateTime<Utc>)>(
        "SELECT employee_id, starts_on, minutes, saved_at FROM staff.work_schedules
         WHERE company_id = $1 AND employee_id = ANY($2) AND removed_at IS NULL
         ORDER BY employee_id, starts_on",
    )
    .bind(company_id)
    .bind(employee_ids)
    .fetch_all(executor)
    .await?
    .into_iter()
    .map(|(employee_id, starts_on, minutes, saved_at)| {
        WorkSchedule::new(company_id, employee_id, starts_on, &minutes, saved_at).map_err(corrupt)
    })
    .collect()
}

#[derive(sqlx::FromRow)]
struct OwnChangeRow {
    removed: bool,
    starts_on: NaiveDate,
    ends_on: Option<NaiveDate>,
    changed_by: Uuid,
    changed_at: DateTime<Utc>,
}

impl OwnChangeRow {
    fn into_change(self) -> OwnExpectedChange {
        OwnExpectedChange {
            removed: self.removed,
            starts_on: self.starts_on,
            ends_on: self.ends_on,
            changed_by: self.changed_by,
            changed_at: self.changed_at,
        }
    }
}

/// For a change of his schedules or of his absences.
pub(super) async fn lock_and_check(
    conn: &mut PgConnection,
    company_id: Uuid,
    employee_id: Uuid,
    read: &ExpectedHoursRead,
) -> Result<(), RepositoryError> {
    let (_, employee_version) = lock_employee(conn, company_id, employee_id).await?;
    if employee_version != read.employee_version {
        return Err(conflict("staff.employees"));
    }
    check_closed_months(conn, company_id, employee_id, &read.closed_months).await?;
    let ids = [employee_id];
    if of_employees(&mut *conn, company_id, &ids).await? != read.schedules {
        return Err(conflict("staff.work_schedules"));
    }
    if absence_repository::of_employees(&mut *conn, company_id, &ids).await? != read.absences {
        return Err(conflict("staff.absences"));
    }
    Ok(())
}

/// For a change of his record, `before` read under the lock of his row.
pub(super) async fn keep_closed_months(
    conn: &mut PgConnection,
    before: &Employee,
    after: &Employee,
) -> Result<(), UseCaseError> {
    let (company_id, ids) = (after.company_id(), [after.id()]);
    let closed = closed_months(conn, company_id, after.id()).await?;
    let schedules = of_employees(&mut *conn, company_id, &ids).await?;
    let absences = absence_repository::of_employees(&mut *conn, company_id, &ids).await?;
    expected_hours::keep_closed_months(before, after, &schedules, &absences, &closed)?;
    Ok(())
}

#[async_trait]
impl WorkScheduleRepository for PgWorkScheduleRepository {
    async fn of_employees(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<Vec<WorkSchedule>, RepositoryError> {
        of_employees(&self.pool, company_id, employee_ids).await
    }

    async fn own_changes(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<OwnExpectedChange>, RepositoryError> {
        Ok(sqlx::query_as::<_, OwnChangeRow>(
            "SELECT c.removed, c.starts_on, c.ends_on, c.changed_by, c.changed_at
             FROM (
               SELECT employee_id, starts_on, NULL::date AS ends_on,
                      removed_at IS NOT NULL AS removed,
                      COALESCE(removed_by, saved_by) AS changed_by,
                      COALESCE(removed_at, saved_at) AS changed_at
               FROM staff.work_schedules WHERE company_id = $1
               UNION ALL
               SELECT employee_id, starts_on, ends_on, removed_at IS NOT NULL,
                      COALESCE(removed_by, created_by), COALESCE(removed_at, created_at)
               FROM staff.absences WHERE company_id = $1
             ) c
             JOIN staff.employees e ON e.id = c.employee_id AND e.company_id = $1
             WHERE c.changed_at >= $2 AND e.user_id = c.changed_by
             ORDER BY c.changed_at DESC, c.employee_id, c.starts_on, c.ends_on
             LIMIT $3",
        )
        .bind(company_id)
        .bind(since)
        .bind(OWN_CHANGES_MAX as i64)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(OwnChangeRow::into_change)
        .collect())
    }

    async fn save(
        &self,
        schedule: &WorkSchedule,
        saved_by: Uuid,
        read: &ExpectedHoursRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_and_check(&mut tx, schedule.company_id(), schedule.employee_id(), read).await?;
        sqlx::query(
            "INSERT INTO staff.work_schedules
               (employee_id, company_id, starts_on, minutes, saved_by, saved_at)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (employee_id, starts_on) DO UPDATE
             SET minutes = EXCLUDED.minutes, saved_by = EXCLUDED.saved_by,
                 saved_at = EXCLUDED.saved_at, removed_by = NULL, removed_at = NULL",
        )
        .bind(schedule.employee_id())
        .bind(schedule.company_id())
        .bind(schedule.starts_on())
        .bind(schedule.minutes())
        .bind(saved_by)
        .bind(schedule.saved_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove(
        &self,
        schedule: &WorkSchedule,
        removed_by: Uuid,
        read: &ExpectedHoursRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_and_check(&mut tx, schedule.company_id(), schedule.employee_id(), read).await?;
        let removed = sqlx::query(
            "UPDATE staff.work_schedules SET removed_by = $4, removed_at = $5
             WHERE employee_id = $1 AND company_id = $2 AND starts_on = $3
               AND removed_at IS NULL",
        )
        .bind(schedule.employee_id())
        .bind(schedule.company_id())
        .bind(schedule.starts_on())
        .bind(removed_by)
        .bind(Utc::now())
        .execute(&mut *tx)
        .await?;
        if removed.rows_affected() != 1 {
            return Err(conflict("staff.work_schedules"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::traits::absence_repository::AbsenceRepository;
    use crate::application::repositories::traits::employee_repository::EmployeeRepository;
    use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
    use crate::application::usecases::fixtures::{FULL_WEEK, World};
    use crate::infra::database::absence_repository::PgAbsenceRepository;
    use crate::infra::database::employee_repository::PgEmployeeRepository;
    use crate::infra::database::testing::{action, actions, migrate};
    use crate::infra::database::time_sheet_closing_repository::PgTimeSheetClosingRepository;

    const SHORT_WEEK: [i32; 7] = [450, 450, 450, 450, 450, 240, 0];

    struct Pg {
        schedules: PgWorkScheduleRepository,
        world: World,
    }

    async fn stored(pool: &PgPool) -> Pg {
        migrate(pool).await;
        let world = World::new();
        let employees = PgEmployeeRepository::new(pool.clone());
        for employee in [&world.jose, &world.maria] {
            employees
                .register(employee, &action(employee.id()))
                .await
                .unwrap();
        }
        Pg {
            schedules: PgWorkScheduleRepository::new(pool.clone()),
            world,
        }
    }

    impl Pg {
        async fn of(&self, employee: &Employee) -> Vec<WorkSchedule> {
            self.schedules
                .of_employees(self.world.company_id, &[employee.id()])
                .await
                .unwrap()
        }

        async fn read(&self, employee: &Employee) -> ExpectedHoursRead {
            ExpectedHoursRead {
                employee_version: employee.version(),
                schedules: self.of(employee).await,
                ..ExpectedHoursRead::default()
            }
        }

        async fn save(&self, schedule: &WorkSchedule, read: &ExpectedHoursRead) -> bool {
            self.schedules
                .save(
                    schedule,
                    self.world.manager_user,
                    read,
                    &action(schedule.employee_id()),
                )
                .await
                .is_ok()
        }

        async fn remove(&self, schedule: &WorkSchedule, read: &ExpectedHoursRead) -> bool {
            self.schedules
                .remove(
                    schedule,
                    self.world.manager_user,
                    read,
                    &action(schedule.employee_id()),
                )
                .await
                .is_ok()
        }
    }

    #[sqlx::test(migrations = false)]
    async fn saves_replaces_and_reads_by_first_day_inside_the_company(pool: PgPool) {
        let pg = stored(&pool).await;
        let jose = &pg.world.jose;
        let november = pg.world.schedule(jose, "2026-11-01", [0; 7]);
        let october = pg.world.schedule(jose, "2026-10-01", FULL_WEEK);
        let corrected = pg.world.schedule(jose, "2026-10-01", SHORT_WEEK);

        for schedule in [&november, &october, &corrected] {
            assert!(pg.save(schedule, &pg.read(jose).await).await);
        }

        assert_eq!(pg.of(jose).await, [corrected, november]);
        assert!(pg.of(&pg.world.maria).await.is_empty());
        assert!(
            pg.schedules
                .of_employees(Uuid::now_v7(), &[jose.id()])
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(actions(&pool, "staff.test").await.len(), 5);
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_schedule_keeps_who_and_when_and_can_be_set_again(pool: PgPool) {
        let pg = stored(&pool).await;
        let jose = &pg.world.jose;
        let october = pg.world.schedule(jose, "2026-10-01", FULL_WEEK);
        assert!(pg.save(&october, &pg.read(jose).await).await);

        assert!(pg.remove(&october, &pg.read(jose).await).await);

        assert!(pg.of(jose).await.is_empty());
        let (by, removed): (Option<Uuid>, bool) = sqlx::query_as(
            "SELECT removed_by, removed_at IS NOT NULL FROM staff.work_schedules
             WHERE employee_id = $1",
        )
        .bind(jose.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((by, removed), (Some(pg.world.manager_user), true));
        assert!(!pg.remove(&october, &pg.read(jose).await).await);
        assert!(pg.save(&october, &pg.read(jose).await).await);
        assert_eq!(pg.of(jose).await, [october]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_change_checked_against_other_schedules_or_closed_months_is_a_conflict(pool: PgPool) {
        let pg = stored(&pool).await;
        let jose = &pg.world.jose;
        let before = pg.read(jose).await;
        let october = pg.world.schedule(jose, "2026-10-01", FULL_WEEK);
        let november = pg.world.schedule(jose, "2026-11-01", [0; 7]);
        assert!(pg.save(&october, &before).await);

        assert!(!pg.save(&november, &before).await);
        assert!(!pg.remove(&october, &before).await);

        let open = pg.read(jose).await;
        let of_another_record = ExpectedHoursRead {
            employee_version: jose.version() + 1,
            ..open.clone()
        };
        assert!(!pg.save(&november, &of_another_record).await);
        assert!(!pg.remove(&october, &of_another_record).await);
        pg.world.close_month(jose, "2026-10");
        let closing = pg.world.store.closings().remove(0);
        let closings = PgTimeSheetClosingRepository::new(pool.clone());
        let read = closings
            .sheet_read(pg.world.company_id, jose.id())
            .await
            .unwrap();
        closings
            .register(&closing, read, &action(closing.id()))
            .await
            .unwrap();
        assert!(!pg.save(&november, &open).await);
        assert!(!pg.remove(&october, &open).await);
        let closed = ExpectedHoursRead {
            closed_months: vec![closing.month()],
            ..open
        };
        assert!(pg.save(&november, &closed).await);
        assert_eq!(pg.of(jose).await, [october, november]);
    }

    #[sqlx::test(migrations = false)]
    async fn own_changes_are_the_last_ones_the_employees_own_user_made(pool: PgPool) {
        let pg = stored(&pool).await;
        let world = &pg.world;
        let (jose, maria) = (&world.jose, &world.maria);
        let (himself, manager) = (world.jose_user, world.manager_user);
        for (employee, starts_on, by) in [
            (jose, "2026-10-01", himself),
            (jose, "2026-11-01", himself),
            (jose, "2026-11-01", manager),
            (maria, "2026-10-01", himself),
        ] {
            let schedule = world.schedule(employee, starts_on, FULL_WEEK);
            pg.schedules
                .save(
                    &schedule,
                    by,
                    &pg.read(employee).await,
                    &action(employee.id()),
                )
                .await
                .unwrap();
        }
        let absences = PgAbsenceRepository::new(pool.clone());
        let vacation = world.absence(jose, "vacation", "2026-10-19", "2026-10-30");
        let before = pg.read(jose).await;
        absences
            .register(&vacation, manager, &before, &action(jose.id()))
            .await
            .unwrap();
        let registered = ExpectedHoursRead {
            absences: vec![vacation],
            ..before
        };
        absences
            .remove(&vacation, himself, &registered, &action(jose.id()))
            .await
            .unwrap();
        let since = Utc::now() - chrono::Duration::hours(1);
        let changes = async |company_id, since| {
            pg.schedules
                .own_changes(company_id, since)
                .await
                .unwrap()
                .into_iter()
                .map(|change| {
                    assert_eq!(change.changed_by, himself);
                    (change.removed, change.starts_on, change.ends_on)
                })
                .collect::<Vec<_>>()
        };

        assert_eq!(
            changes(world.company_id, since).await,
            [
                (true, vacation.starts_on(), Some(vacation.ends_on())),
                (false, "2026-10-01".parse().unwrap(), None),
            ]
        );
        let later = since + chrono::Duration::hours(2);
        assert!(changes(world.company_id, later).await.is_empty());
        assert!(changes(Uuid::now_v7(), since).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn another_company_changes_nothing_and_a_purge_takes_the_schedules(pool: PgPool) {
        let pg = stored(&pool).await;
        let jose = &pg.world.jose;
        let october = pg.world.schedule(jose, "2026-10-01", FULL_WEEK);
        let from_another = WorkSchedule::new(
            Uuid::now_v7(),
            jose.id(),
            october.starts_on(),
            &SHORT_WEEK,
            Utc::now(),
        )
        .unwrap();

        let nothing = pg.read(jose).await;
        assert!(!pg.save(&from_another, &nothing).await);
        assert!(pg.save(&october, &nothing).await);
        assert!(!pg.remove(&from_another, &nothing).await);
        assert_eq!(pg.of(jose).await, [october]);

        PgEmployeeRepository::new(pool.clone())
            .purge(jose, &action(jose.id()))
            .await
            .unwrap();

        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM staff.work_schedules")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
    }
}
