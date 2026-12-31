use async_trait::async_trait;
use chrono::{NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, outbox};
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use super::work_schedule_repository::lock_and_check;
use super::{conflict, corrupt};
use crate::application::repositories::traits::absence_repository::AbsenceRepository;
use crate::application::repositories::traits::work_schedule_repository::ExpectedHoursRead;
use crate::enterprise::entities::absence::{Absence, AbsenceRecord};
use crate::enterprise::value_objects::absence_kind::AbsenceKind;

pub struct PgAbsenceRepository {
    pool: PgPool,
}

impl PgAbsenceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct AbsenceRow {
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    kind: String,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
}

impl AbsenceRow {
    fn into_absence(self) -> Result<Absence, RepositoryError> {
        Absence::restore(AbsenceRecord {
            id: self.id,
            company_id: self.company_id,
            employee_id: self.employee_id,
            kind: AbsenceKind::parse(&self.kind).map_err(corrupt)?,
            starts_on: self.starts_on,
            ends_on: self.ends_on,
        })
        .map_err(corrupt)
    }
}

pub(super) async fn of_employees(
    executor: impl PgExecutor<'_>,
    company_id: Uuid,
    employee_ids: &[Uuid],
) -> Result<Vec<Absence>, RepositoryError> {
    sqlx::query_as::<_, AbsenceRow>(
        "SELECT id, company_id, employee_id, kind, starts_on, ends_on FROM staff.absences
         WHERE company_id = $1 AND employee_id = ANY($2) AND removed_at IS NULL
         ORDER BY employee_id, starts_on",
    )
    .bind(company_id)
    .bind(employee_ids)
    .fetch_all(executor)
    .await?
    .into_iter()
    .map(AbsenceRow::into_absence)
    .collect()
}

#[async_trait]
impl AbsenceRepository for PgAbsenceRepository {
    async fn of_employees(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<Vec<Absence>, RepositoryError> {
        of_employees(&self.pool, company_id, employee_ids).await
    }

    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Absence>, RepositoryError> {
        sqlx::query_as::<_, AbsenceRow>(
            "SELECT id, company_id, employee_id, kind, starts_on, ends_on FROM staff.absences
             WHERE company_id = $1 AND id = $2 AND removed_at IS NULL",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(AbsenceRow::into_absence)
        .transpose()
    }

    async fn register(
        &self,
        absence: &Absence,
        created_by: Uuid,
        read: &ExpectedHoursRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_and_check(&mut tx, absence.company_id(), absence.employee_id(), read).await?;
        sqlx::query(
            "INSERT INTO staff.absences
               (id, company_id, employee_id, kind, starts_on, ends_on, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(absence.id())
        .bind(absence.company_id())
        .bind(absence.employee_id())
        .bind(absence.kind().as_str())
        .bind(absence.starts_on())
        .bind(absence.ends_on())
        .bind(created_by)
        .bind(Utc::now())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove(
        &self,
        absence: &Absence,
        removed_by: Uuid,
        read: &ExpectedHoursRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_and_check(&mut tx, absence.company_id(), absence.employee_id(), read).await?;
        let removed = sqlx::query(
            "UPDATE staff.absences SET removed_by = $3, removed_at = $4
             WHERE company_id = $1 AND id = $2 AND removed_at IS NULL",
        )
        .bind(absence.company_id())
        .bind(absence.id())
        .bind(removed_by)
        .bind(Utc::now())
        .execute(&mut *tx)
        .await?;
        if removed.rows_affected() != 1 {
            return Err(conflict("staff.absences"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::traits::employee_repository::EmployeeRepository;
    use crate::application::usecases::fixtures::{FULL_WEEK, World};
    use crate::enterprise::entities::employee::Employee;
    use crate::enterprise::value_objects::month::Month;
    use crate::infra::database::employee_repository::PgEmployeeRepository;
    use crate::infra::database::lock_employee;
    use crate::infra::database::testing::{action, actions, migrate};

    struct Pg {
        absences: PgAbsenceRepository,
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
            absences: PgAbsenceRepository::new(pool.clone()),
            world,
        }
    }

    impl Pg {
        async fn read(&self, employee: &Employee) -> ExpectedHoursRead {
            ExpectedHoursRead {
                employee_version: employee.version(),
                absences: self
                    .absences
                    .of_employees(self.world.company_id, &[employee.id()])
                    .await
                    .unwrap(),
                ..ExpectedHoursRead::default()
            }
        }

        async fn register(&self, absence: &Absence, read: &ExpectedHoursRead) -> bool {
            self.absences
                .register(
                    absence,
                    self.world.manager_user,
                    read,
                    &action(absence.employee_id()),
                )
                .await
                .is_ok()
        }

        async fn remove(&self, absence: &Absence, read: &ExpectedHoursRead) -> bool {
            self.absences
                .remove(
                    absence,
                    self.world.manager_user,
                    read,
                    &action(absence.employee_id()),
                )
                .await
                .is_ok()
        }
    }

    #[sqlx::test(migrations = false)]
    async fn registers_and_reads_every_kind_by_first_day_inside_the_company(pool: PgPool) {
        let pg = stored(&pool).await;
        let world = &pg.world;
        let jose = &world.jose;
        let vacation = world.absence(jose, "vacation", "2026-10-19", "2026-10-30");
        let day_off = world.absence(jose, "day_off", "2026-10-17", "2026-10-17");
        let justified = world.absence(jose, "justified_absence", "2026-10-14", "2026-10-14");
        let absence = world.absence(jose, "absence", "2026-10-13", "2026-10-13");

        for absence in [&vacation, &day_off, &justified, &absence] {
            assert!(pg.register(absence, &pg.read(jose).await).await);
        }

        assert_eq!(
            pg.read(jose).await.absences,
            [absence, justified, day_off, vacation]
        );
        assert!(pg.read(&world.maria).await.absences.is_empty());
        let find = |company_id| pg.absences.find_by_id(company_id, vacation.id());
        assert_eq!(find(world.company_id).await.unwrap(), Some(vacation));
        assert_eq!(find(Uuid::now_v7()).await.unwrap(), None);
        let of_another = pg
            .absences
            .of_employees(Uuid::now_v7(), &[jose.id()])
            .await
            .unwrap();
        assert!(of_another.is_empty());
        assert_eq!(actions(&pool, "staff.test").await.len(), 6);
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_absence_keeps_who_and_when_and_is_read_no_more(pool: PgPool) {
        let pg = stored(&pool).await;
        let world = &pg.world;
        let jose = &world.jose;
        let vacation = world.absence(jose, "vacation", "2026-10-19", "2026-10-30");
        assert!(pg.register(&vacation, &pg.read(jose).await).await);

        assert!(pg.remove(&vacation, &pg.read(jose).await).await);

        let read = pg.read(jose).await;
        assert!(read.absences.is_empty());
        assert!(!pg.remove(&vacation, &read).await);
        let found = pg
            .absences
            .find_by_id(world.company_id, vacation.id())
            .await
            .unwrap();
        assert_eq!(found, None);
        let kept: (Uuid, Option<Uuid>, bool) = sqlx::query_as(
            "SELECT created_by, removed_by, removed_at IS NOT NULL FROM staff.absences
             WHERE id = $1",
        )
        .bind(vacation.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(kept, (world.manager_user, Some(world.manager_user), true));
    }

    #[sqlx::test(migrations = false)]
    async fn a_change_checked_against_anything_else_than_what_is_stored_is_a_conflict(
        pool: PgPool,
    ) {
        let pg = stored(&pool).await;
        let world = &pg.world;
        let jose = &world.jose;
        let vacation = world.absence(jose, "vacation", "2026-10-19", "2026-10-30");
        let same_day = world.absence(jose, "day_off", "2026-10-19", "2026-10-19");
        let nothing = pg.read(jose).await;
        assert!(pg.register(&vacation, &nothing).await);

        assert!(!pg.register(&same_day, &nothing).await);
        assert!(!pg.remove(&vacation, &nothing).await);
        let another_schedule = ExpectedHoursRead {
            schedules: vec![world.schedule(jose, "2026-10-01", FULL_WEEK)],
            ..pg.read(jose).await
        };
        assert!(!pg.remove(&vacation, &another_schedule).await);
        let reopened_since = ExpectedHoursRead {
            closed_months: vec![Month::parse("2026-09").unwrap()],
            ..pg.read(jose).await
        };
        assert!(!pg.remove(&vacation, &reopened_since).await);
        let of_another_record = ExpectedHoursRead {
            employee_version: jose.version() + 1,
            ..pg.read(jose).await
        };
        assert!(!pg.remove(&vacation, &of_another_record).await);
        assert_eq!(pg.read(jose).await.absences, [vacation]);
        assert!(pg.remove(&vacation, &pg.read(jose).await).await);
    }

    async fn until_two_wait(pool: &PgPool) {
        for _ in 0..200 {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(pool)
            .await
            .unwrap();
            if waiting == 2 {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("the two never waited for the employee's row");
    }

    /// Both were checked before either was saved: his row's lock puts one after the other.
    #[sqlx::test(migrations = false)]
    async fn two_absences_of_one_day_sent_at_once_save_one(pool: PgPool) {
        let pg = stored(&pool).await;
        let world = &pg.world;
        let jose = &world.jose;
        let read = pg.read(jose).await;
        let vacation = world.absence(jose, "vacation", "2026-10-19", "2026-10-30");
        let day_off = world.absence(jose, "day_off", "2026-10-19", "2026-10-19");
        let mut held = pool.begin().await.unwrap();
        lock_employee(&mut held, world.company_id, jose.id())
            .await
            .unwrap();

        let (first, second, ()) = tokio::join!(
            pg.register(&vacation, &read),
            pg.register(&day_off, &read),
            async {
                until_two_wait(&pool).await;
                held.rollback().await.unwrap();
            }
        );

        assert_ne!(first, second);
        assert_eq!(pg.read(jose).await.absences.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn another_company_changes_nothing_and_a_purge_takes_the_absences(pool: PgPool) {
        let pg = stored(&pool).await;
        let world = &pg.world;
        let jose = &world.jose;
        let vacation = world.absence(jose, "vacation", "2026-10-19", "2026-10-30");
        let from_another = Absence::restore(AbsenceRecord {
            id: vacation.id(),
            company_id: Uuid::now_v7(),
            employee_id: jose.id(),
            kind: vacation.kind(),
            starts_on: vacation.starts_on(),
            ends_on: vacation.ends_on(),
        })
        .unwrap();
        let nothing = pg.read(jose).await;

        assert!(!pg.register(&from_another, &nothing).await);
        assert!(pg.register(&vacation, &nothing).await);
        assert!(!pg.remove(&from_another, &nothing).await);
        assert_eq!(pg.read(jose).await.absences, [vacation]);

        PgEmployeeRepository::new(pool.clone())
            .purge(jose, &action(jose.id()))
            .await
            .unwrap();

        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM staff.absences")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
    }
}
