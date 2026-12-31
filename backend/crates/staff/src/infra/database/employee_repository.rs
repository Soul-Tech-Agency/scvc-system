use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::salary_ledger_repository::lock_employee_any;
use super::termination_repository::access_kept;
use super::work_schedule_repository::keep_closed_months;
use super::{conflict, corrupt};
use crate::application::repositories::traits::employee_repository::{
    EmployeeFilter, EmployeeRepository, StatusFilter,
};
use crate::enterprise::entities::employee::{Employee, EmployeeRecord, punched_after};
use crate::enterprise::value_objects::calendar::{date_of, end_of};
use crate::enterprise::value_objects::employment_kind::EmploymentKind;
use crate::enterprise::value_objects::salary::{SalaryTerms, SalaryTermsRecord};

macro_rules! select_employees {
    () => {
        "SELECT id, company_id, partner_id, kind, user_id, job_title, admitted_on, terminated_on,
                notes, expected_to_punch, cost_center_id, version, created_at, deleted_at, salary_amount,
                salary_due_rule, salary_pay_day, salary_category_id, salary_starts_month,
                salary_informed_paid_month
         FROM (SELECT e.id, e.company_id, e.partner_id, e.kind, e.user_id, e.job_title,
                      e.admitted_on, e.terminated_on, e.notes, e.expected_to_punch, e.cost_center_id, e.version,
                      e.created_at, e.deleted_at, s.amount AS salary_amount,
                      s.due_rule AS salary_due_rule, s.pay_day AS salary_pay_day,
                      s.category_id AS salary_category_id, s.starts_month AS salary_starts_month,
                      s.informed_paid_month AS salary_informed_paid_month
               FROM staff.employees e
               LEFT JOIN staff.employee_salaries s
                 ON s.employee_id = e.id AND s.company_id = e.company_id) employees"
    };
}

/// The employee row with his terms, locked for the salary ledger (E1-M1). `FOR NO KEY
/// UPDATE` conflicts with the use cases' `UPDATE` and with itself, and lets punch inserts
/// (`KEY SHARE`) through. No `deleted_at` filter: a removed employee's ledger still
/// receives finance's answers (N1).
pub(super) const LOCK_EMPLOYEE: &str =
    "SELECT e.id, e.company_id, e.partner_id, e.kind, e.user_id, e.job_title, e.admitted_on,
        e.terminated_on, e.notes, e.expected_to_punch, e.cost_center_id, e.version, e.created_at, e.deleted_at,
        s.amount AS salary_amount, s.due_rule AS salary_due_rule, s.pay_day AS salary_pay_day,
        s.category_id AS salary_category_id, s.starts_month AS salary_starts_month,
        s.informed_paid_month AS salary_informed_paid_month
 FROM staff.employees e
 LEFT JOIN staff.employee_salaries s ON s.employee_id = e.id AND s.company_id = e.company_id
 WHERE e.id = $1 AND e.company_id = $2
 FOR NO KEY UPDATE OF e";

macro_rules! list_filter {
    () => {
        " WHERE company_id = $1 AND deleted_at IS NULL
            AND ($2::text = 'all'
                 OR ($2 = 'active' AND (terminated_on IS NULL OR terminated_on >= $3))
                 OR ($2 = 'terminated' AND terminated_on < $3))
            AND ($4::text IS NULL OR kind = $4)
            AND ($5::uuid IS NULL OR partner_id = $5)"
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct EmployeeRow {
    id: Uuid,
    company_id: Uuid,
    partner_id: Uuid,
    kind: String,
    user_id: Option<Uuid>,
    job_title: String,
    admitted_on: NaiveDate,
    terminated_on: Option<NaiveDate>,
    notes: Option<String>,
    expected_to_punch: Option<bool>,
    cost_center_id: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    salary_amount: Option<i64>,
    salary_due_rule: Option<String>,
    salary_pay_day: Option<i16>,
    salary_category_id: Option<Uuid>,
    salary_starts_month: Option<NaiveDate>,
    salary_informed_paid_month: Option<NaiveDate>,
}

impl EmployeeRow {
    fn salary(&mut self) -> Result<Option<SalaryTerms>, RepositoryError> {
        let (Some(amount), Some(due_rule), Some(category_id), Some(starts_month)) = (
            self.salary_amount,
            self.salary_due_rule.take(),
            self.salary_category_id,
            self.salary_starts_month,
        ) else {
            return Ok(None);
        };
        SalaryTerms::restore(SalaryTermsRecord {
            amount,
            due_rule,
            pay_day: self.salary_pay_day,
            category_id,
            starts_month,
            informed_paid_month: self.salary_informed_paid_month,
        })
        .map(Some)
        .map_err(corrupt)
    }

    pub(super) fn into_employee(mut self) -> Result<Employee, RepositoryError> {
        let salary = self.salary()?;
        Employee::restore(EmployeeRecord {
            id: self.id,
            company_id: self.company_id,
            partner_id: self.partner_id,
            kind: EmploymentKind::parse(&self.kind).map_err(corrupt)?,
            user_id: self.user_id,
            job_title: self.job_title,
            admitted_on: self.admitted_on,
            terminated_on: self.terminated_on,
            notes: self.notes,
            expected_to_punch: self.expected_to_punch,
            cost_center_id: self.cost_center_id,
            salary,
            version: self.version,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

fn employees(rows: Vec<EmployeeRow>) -> Result<Vec<Employee>, RepositoryError> {
    rows.into_iter().map(EmployeeRow::into_employee).collect()
}

fn status(filter: StatusFilter) -> &'static str {
    match filter {
        StatusFilter::Active => "active",
        StatusFilter::Terminated => "terminated",
        StatusFilter::All => "all",
    }
}

pub struct PgEmployeeRepository {
    pool: PgPool,
}

impl PgEmployeeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn fetch(
        &self,
        query: &'static str,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Employee>, RepositoryError> {
        sqlx::query_as::<_, EmployeeRow>(query)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(EmployeeRow::into_employee)
            .transpose()
    }
}

#[async_trait]
impl EmployeeRepository for PgEmployeeRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Employee>, RepositoryError> {
        self.fetch(
            concat!(
                select_employees!(),
                " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
            ),
            company_id,
            id,
        )
        .await
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Employee>, RepositoryError> {
        self.fetch(
            concat!(select_employees!(), " WHERE company_id = $1 AND id = $2"),
            company_id,
            id,
        )
        .await
    }

    async fn find_current_by_user(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        today: NaiveDate,
    ) -> Result<Option<Employee>, RepositoryError> {
        sqlx::query_as::<_, EmployeeRow>(concat!(
            select_employees!(),
            " WHERE company_id = $1 AND user_id = $2 AND deleted_at IS NULL
                AND admitted_on <= $3 AND (terminated_on IS NULL OR terminated_on >= $3)
              ORDER BY admitted_on DESC, id DESC
              LIMIT 1"
        ))
        .bind(company_id)
        .bind(user_id)
        .bind(today)
        .fetch_optional(&self.pool)
        .await?
        .map(EmployeeRow::into_employee)
        .transpose()
    }

    async fn find_upcoming_by_user(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        today: NaiveDate,
    ) -> Result<Option<Employee>, RepositoryError> {
        sqlx::query_as::<_, EmployeeRow>(concat!(
            select_employees!(),
            " WHERE company_id = $1 AND user_id = $2 AND deleted_at IS NULL AND admitted_on > $3
              ORDER BY admitted_on, id
              LIMIT 1"
        ))
        .bind(company_id)
        .bind(user_id)
        .bind(today)
        .fetch_optional(&self.pool)
        .await?
        .map(EmployeeRow::into_employee)
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &EmployeeFilter,
        page: &PageRequest,
    ) -> Result<Page<Employee>, RepositoryError> {
        let kind = filter.kind.map(EmploymentKind::as_str);
        let rows = sqlx::query_as::<_, EmployeeRow>(concat!(
            select_employees!(),
            list_filter!(),
            " ORDER BY admitted_on DESC, id DESC LIMIT $6 OFFSET $7"
        ))
        .bind(company_id)
        .bind(status(filter.status))
        .bind(filter.today)
        .bind(kind)
        .bind(filter.partner_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM staff.employees",
            list_filter!()
        ))
        .bind(company_id)
        .bind(status(filter.status))
        .bind(filter.today)
        .bind(kind)
        .bind(filter.partner_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page {
            items: employees(rows)?,
            total,
        })
    }

    async fn all(&self, company_id: Uuid) -> Result<Vec<Employee>, RepositoryError> {
        employees(
            sqlx::query_as::<_, EmployeeRow>(concat!(
                select_employees!(),
                " WHERE company_id = $1 AND deleted_at IS NULL ORDER BY admitted_on, id"
            ))
            .bind(company_id)
            .fetch_all(&self.pool)
            .await?,
        )
    }

    async fn of_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<Vec<Employee>, RepositoryError> {
        employees(
            sqlx::query_as::<_, EmployeeRow>(concat!(
                select_employees!(),
                " WHERE company_id = $1 AND partner_id = $2 AND deleted_at IS NULL
                  ORDER BY admitted_on, id"
            ))
            .bind(company_id)
            .bind(partner_id)
            .fetch_all(&self.pool)
            .await?,
        )
    }

    async fn account_in_use(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        except: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM staff.employees
               WHERE company_id = $1 AND user_id = $2 AND id <> $3
                 AND deleted_at IS NULL AND terminated_on IS NULL)",
        )
        .bind(company_id)
        .bind(user_id)
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn keeping_access(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        today: NaiveDate,
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        let found: Vec<Uuid> = sqlx::query_scalar(concat!(
            "SELECT e.id FROM staff.employees e
             WHERE e.company_id = $2 AND e.id = ANY($3) AND e.terminated_on IS NOT NULL AND ",
            access_kept!()
        ))
        .bind(today)
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(found.into_iter().collect())
    }

    #[cfg(test)]
    async fn register(
        &self,
        employee: &Employee,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        insert_employee(&mut tx, employee).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    #[cfg(test)]
    async fn save(
        &self,
        employee: &Employee,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        update_employee(&mut tx, employee)
            .await
            .map_err(super::salary_ledger_repository::into_repository)?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge(
        &self,
        employee: &Employee,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let locked: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM staff.employees WHERE id = $1 AND company_id = $2 FOR UPDATE",
        )
        .bind(employee.id())
        .bind(employee.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        if locked.is_none() {
            return Err(conflict("staff.employees"));
        }
        let live: bool = sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM staff.salary_launches
               WHERE company_id = $1 AND employee_id = $2
                 AND status IN ('requested', 'launched', 'withdrawing'))",
        )
        .bind(employee.company_id())
        .bind(employee.id())
        .fetch_one(&mut *tx)
        .await?;
        if live {
            return Err(conflict("staff.salary_launches"));
        }
        for statement in [
            "DELETE FROM staff.salary_launches WHERE company_id = $1 AND employee_id = $2",
            "DELETE FROM staff.salary_stops WHERE company_id = $1 AND employee_id = $2",
            "DELETE FROM staff.employee_salary_history WHERE company_id = $1 AND employee_id = $2",
            "DELETE FROM staff.employee_salaries WHERE company_id = $1 AND employee_id = $2",
            "DELETE FROM staff.time_sheet_closings WHERE company_id = $1 AND employee_id = $2",
            "DELETE FROM staff.time_clock_invitations WHERE company_id = $1 AND employee_id = $2",
        ] {
            sqlx::query(statement)
                .bind(employee.company_id())
                .bind(employee.id())
                .execute(&mut *tx)
                .await?;
        }
        let deleted = sqlx::query("DELETE FROM staff.employees WHERE id = $1 AND company_id = $2")
            .bind(employee.id())
            .bind(employee.company_id())
            .execute(&mut *tx)
            .await?;
        if deleted.rows_affected() != 1 {
            return Err(conflict("staff.employees"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

pub(super) async fn insert_employee(
    conn: &mut PgConnection,
    employee: &Employee,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO staff.employees
           (id, company_id, partner_id, kind, user_id, job_title, admitted_on, terminated_on,
            notes, version, created_at, deleted_at, expected_to_punch,
            cost_center_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(employee.id())
    .bind(employee.company_id())
    .bind(employee.partner_id())
    .bind(employee.kind().as_str())
    .bind(employee.user_id())
    .bind(employee.job_title())
    .bind(employee.admitted_on())
    .bind(employee.terminated_on())
    .bind(employee.notes())
    .bind(employee.version())
    .bind(employee.created_at())
    .bind(employee.deleted_at())
    .bind(employee.expected_to_punch())
    .bind(employee.cost_center_id())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The `UPDATE` with the version read; it also takes the employee row's lock. A changed or undone
/// `terminated_on` clears `termination_published_at`, so the date in force is published again.
/// Under the row's lock, a punch that counts after his last day is refused with its date, and so
/// is what a closed month doesn't allow.
pub(super) async fn update_employee(
    conn: &mut PgConnection,
    employee: &Employee,
) -> Result<(), UseCaseError> {
    let stored = lock_employee_any(conn, employee.company_id(), employee.id())
        .await?
        .ok_or_else(|| conflict("staff.employees"))?;
    let updated = sqlx::query(
        "UPDATE staff.employees
         SET user_id = $3, job_title = $4, admitted_on = $5, terminated_on = $6, notes = $7,
             deleted_at = $8, expected_to_punch = $10, cost_center_id = $11,
             version = version + 1,
             termination_published_at = CASE WHEN terminated_on IS NOT DISTINCT FROM $6
                                             THEN termination_published_at END
         WHERE id = $1 AND company_id = $2 AND version = $9",
    )
    .bind(employee.id())
    .bind(employee.company_id())
    .bind(employee.user_id())
    .bind(employee.job_title())
    .bind(employee.admitted_on())
    .bind(employee.terminated_on())
    .bind(employee.notes())
    .bind(employee.deleted_at())
    .bind(employee.version())
    .bind(employee.expected_to_punch())
    .bind(employee.cost_center_id())
    .execute(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    if updated.rows_affected() != 1 {
        return Err(conflict("staff.employees").into());
    }
    keep_closed_months(conn, &stored, employee).await?;
    if let Some(last_day) = employee
        .terminated_on()
        .filter(|_| employee.deleted_at().is_none())
    {
        let latest: Option<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT max(punched_at) FROM staff.time_punches
             WHERE company_id = $1 AND employee_id = $2 AND NOT disregarded
               AND punched_at >= $3",
        )
        .bind(employee.company_id())
        .bind(employee.id())
        .bind(end_of(last_day))
        .fetch_one(&mut *conn)
        .await
        .map_err(RepositoryError::from)?;
        if let Some(moment) = latest {
            return Err(punched_after(last_day, date_of(moment)).into());
        }
    }
    sqlx::query(
        "DELETE FROM staff.time_clock_invitations i
         USING staff.employees e
         WHERE e.id = $1 AND e.company_id = $2
           AND i.employee_id = e.id AND i.company_id = e.company_id
           AND (e.user_id IS NOT NULL OR e.deleted_at IS NOT NULL
                OR e.terminated_on < (now() AT TIME ZONE 'America/Sao_Paulo')::date)",
    )
    .bind(employee.id())
    .bind(employee.company_id())
    .execute(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    Ok(())
}

/// Writes the terms (the salary is never deleted by an update, Q-D4).
pub(super) async fn write_salary(
    conn: &mut PgConnection,
    employee: &Employee,
    now: DateTime<Utc>,
) -> Result<(), RepositoryError> {
    let Some(terms) = employee.salary() else {
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO staff.employee_salaries
           (employee_id, company_id, amount, due_rule, pay_day, category_id, starts_month,
            informed_paid_month, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT (employee_id) DO UPDATE
         SET amount = EXCLUDED.amount, due_rule = EXCLUDED.due_rule,
             pay_day = EXCLUDED.pay_day, category_id = EXCLUDED.category_id,
             starts_month = EXCLUDED.starts_month,
             informed_paid_month = EXCLUDED.informed_paid_month,
             updated_at = EXCLUDED.updated_at
         WHERE staff.employee_salaries.company_id = EXCLUDED.company_id
           AND (staff.employee_salaries.amount, staff.employee_salaries.due_rule,
                staff.employee_salaries.pay_day, staff.employee_salaries.category_id,
                staff.employee_salaries.starts_month, staff.employee_salaries.informed_paid_month)
               IS DISTINCT FROM
               (EXCLUDED.amount, EXCLUDED.due_rule, EXCLUDED.pay_day, EXCLUDED.category_id,
                EXCLUDED.starts_month, EXCLUDED.informed_paid_month)",
    )
    .bind(employee.id())
    .bind(employee.company_id())
    .bind(terms.amount())
    .bind(terms.due_rule().as_str())
    .bind(terms.pay_day().map(i16::from))
    .bind(terms.category_id())
    .bind(terms.starts_month().first_day())
    .bind(terms.informed_paid_month().map(|month| month.first_day()))
    .bind(now)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
    use crate::application::repositories::traits::work_schedule_repository::{
        ExpectedHoursRead, WorkScheduleRepository,
    };
    use crate::application::usecases::fixtures::{FULL_WEEK, World, date, rule_code};
    use crate::infra::database::testing::{action, migrate};
    use crate::infra::database::time_sheet_closing_repository::PgTimeSheetClosingRepository;
    use crate::infra::database::work_schedule_repository::PgWorkScheduleRepository;

    async fn stored(pool: &PgPool) -> (PgEmployeeRepository, World) {
        migrate(pool).await;
        let world = World::new();
        let repository = PgEmployeeRepository::new(pool.clone());
        for employee in [&world.jose, &world.maria, &world.antonio] {
            repository
                .register(employee, &action(employee.id()))
                .await
                .unwrap();
        }
        (repository, world)
    }

    fn page() -> PageRequest {
        PageRequest::new(None, None).unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn registers_reads_back_and_finds_the_employee_by_his_account(pool: PgPool) {
        let (repository, world) = stored(&pool).await;

        let jose = repository
            .find_by_id(world.company_id, world.jose.id())
            .await
            .unwrap()
            .unwrap();
        let own = repository
            .find_current_by_user(world.company_id, world.jose_user, date("2026-10-16"))
            .await
            .unwrap();
        let before_admission = repository
            .find_current_by_user(world.company_id, world.jose_user, date("2024-02-29"))
            .await
            .unwrap();
        let elsewhere = repository
            .find_by_id(Uuid::now_v7(), world.jose.id())
            .await
            .unwrap();

        assert_eq!(jose.job_title(), world.jose.job_title());
        assert_eq!(
            jose.created_at().timestamp_micros(),
            world.jose.created_at().timestamp_micros()
        );
        assert_eq!(own.map(|employee| employee.id()), Some(world.jose.id()));
        assert!(before_admission.is_none());
        assert!(elsewhere.is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn the_choice_of_showing_without_punches_is_empty_until_someone_makes_it(pool: PgPool) {
        let (repository, world) = stored(&pool).await;
        let read = || async {
            repository
                .find_by_id(world.company_id, world.maria.id())
                .await
                .unwrap()
                .unwrap()
        };

        let mut maria = read().await;
        assert_eq!(maria.expected_to_punch(), None);
        for choice in [Some(false), Some(true), None] {
            maria.change_expected_to_punch(choice);
            repository.save(&maria, &action(maria.id())).await.unwrap();
            maria = read().await;
            assert_eq!(maria.expected_to_punch(), choice);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_sector_is_empty_until_set_and_is_kept_and_cleared(pool: PgPool) {
        let (repository, world) = stored(&pool).await;
        let read = || async {
            repository
                .find_by_id(world.company_id, world.maria.id())
                .await
                .unwrap()
                .unwrap()
        };

        let mut maria = read().await;
        assert_eq!(maria.cost_center_id(), None);
        for sector in [Some(Uuid::now_v7()), None] {
            maria.change_cost_center(sector);
            repository.save(&maria, &action(maria.id())).await.unwrap();
            maria = read().await;
            assert_eq!(maria.cost_center_id(), sector);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn lists_by_status_kind_and_partner_newest_admission_first(pool: PgPool) {
        let (repository, world) = stored(&pool).await;
        let mut maria = world.maria.clone();
        maria.terminate(Some(date("2025-01-31")), None).unwrap();
        repository.save(&maria, &action(maria.id())).await.unwrap();
        let filter = |status: StatusFilter, kind: Option<EmploymentKind>| EmployeeFilter {
            status,
            kind,
            partner_id: None,
            today: date("2026-10-16"),
        };

        let active = repository
            .list(
                world.company_id,
                &filter(StatusFilter::Active, None),
                &page(),
            )
            .await
            .unwrap();
        let terminated = repository
            .list(
                world.company_id,
                &filter(StatusFilter::Terminated, None),
                &page(),
            )
            .await
            .unwrap();
        let diaristas = repository
            .list(
                world.company_id,
                &filter(StatusFilter::All, Some(EmploymentKind::DayLaborer)),
                &page(),
            )
            .await
            .unwrap();
        let of_jose = repository
            .list(
                world.company_id,
                &EmployeeFilter {
                    partner_id: Some(world.jose.partner_id()),
                    ..filter(StatusFilter::All, None)
                },
                &page(),
            )
            .await
            .unwrap();

        let ids = |page: &Page<Employee>| page.items.iter().map(Employee::id).collect::<Vec<_>>();
        assert_eq!(ids(&active), [world.antonio.id(), world.jose.id()]);
        assert_eq!(active.total, 2);
        assert_eq!(ids(&terminated), [world.maria.id()]);
        assert_eq!(ids(&diaristas), [world.antonio.id()]);
        assert_eq!(ids(&of_jose), [world.jose.id()]);
    }

    #[sqlx::test(migrations = false)]
    async fn saving_needs_the_version_read_and_bumps_it(pool: PgPool) {
        let (repository, world) = stored(&pool).await;
        let mut jose = world.jose.clone();
        jose.change_job_title(Some("Encarregado")).unwrap();

        repository.save(&jose, &action(jose.id())).await.unwrap();
        let stale = repository.save(&jose, &action(jose.id())).await;
        let stored = repository
            .find_by_id(world.company_id, jose.id())
            .await
            .unwrap()
            .unwrap();

        assert!(matches!(stale, Err(RepositoryError::Conflict(_))));
        assert_eq!(stored.version(), 2);
        assert_eq!(stored.job_title(), "Encarregado");
    }

    #[sqlx::test(migrations = false)]
    async fn a_closed_month_refuses_the_dates_and_the_removal_that_would_change_it(pool: PgPool) {
        let (_, world) = stored(&pool).await;
        let jose = &world.jose;
        let schedule = world.schedule(jose, "2026-09-01", FULL_WEEK);
        PgWorkScheduleRepository::new(pool.clone())
            .save(
                &schedule,
                world.manager_user,
                &ExpectedHoursRead {
                    employee_version: jose.version(),
                    ..ExpectedHoursRead::default()
                },
                &action(jose.id()),
            )
            .await
            .unwrap();
        world.close_month(jose, "2026-09");
        let closing = world.store.closings().remove(0);
        let closings = PgTimeSheetClosingRepository::new(pool.clone());
        let read = closings
            .sheet_read(world.company_id, jose.id())
            .await
            .unwrap();
        closings
            .register(&closing, read, &action(closing.id()))
            .await
            .unwrap();
        let saved = async |change: fn(&mut Employee)| {
            let mut jose = world.jose.clone();
            change(&mut jose);
            let mut tx = pool.begin().await.unwrap();
            update_employee(&mut tx, &jose).await
        };

        let before_its_end = saved(|jose| jose.change_termination(Some(date("2026-09-29")))).await;
        let at_its_end = saved(|jose| jose.change_termination(Some(date("2026-09-30")))).await;
        let removed = saved(Employee::remove).await;

        assert_eq!(rule_code(before_its_end), "month_closed");
        assert!(at_its_end.is_ok());
        assert_eq!(rule_code(removed), "employee_has_records");
    }

    #[sqlx::test(migrations = false)]
    async fn one_active_employee_per_person_and_per_account(pool: PgPool) {
        let (repository, world) = stored(&pool).await;
        let twin = Employee::new(crate::enterprise::entities::employee::NewEmployee {
            company_id: world.company_id,
            partner_id: world.jose.partner_id(),
            kind: Some("registered"),
            user_id: None,
            job_title: Some("Operador"),
            admitted_on: Some(date("2026-10-01")),
            notes: None,
        })
        .unwrap();
        let same_account = Employee::new(crate::enterprise::entities::employee::NewEmployee {
            company_id: world.company_id,
            partner_id: Uuid::now_v7(),
            kind: Some("registered"),
            user_id: Some(world.jose_user),
            job_title: Some("Operador"),
            admitted_on: Some(date("2026-10-01")),
            notes: None,
        })
        .unwrap();

        for employee in [&twin, &same_account] {
            assert!(matches!(
                repository.register(employee, &action(employee.id())).await,
                Err(RepositoryError::Conflict(_))
            ));
        }
        assert!(
            repository
                .account_in_use(world.company_id, world.jose_user, Uuid::now_v7())
                .await
                .unwrap()
        );
        assert!(
            !repository
                .account_in_use(world.company_id, world.jose_user, world.jose.id())
                .await
                .unwrap()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn removed_employees_leave_the_reads_and_purge_deletes_the_row(pool: PgPool) {
        let (repository, world) = stored(&pool).await;
        let mut maria = world.maria.clone();
        maria.remove();
        repository.save(&maria, &action(maria.id())).await.unwrap();

        let gone = repository
            .find_by_id(world.company_id, maria.id())
            .await
            .unwrap();
        let any = repository
            .find_any(world.company_id, maria.id())
            .await
            .unwrap()
            .unwrap();
        let all = repository.all(world.company_id).await.unwrap();
        repository.purge(&any, &action(maria.id())).await.unwrap();

        assert!(gone.is_none());
        assert_eq!(all.len(), 2);
        assert!(
            repository
                .find_any(world.company_id, maria.id())
                .await
                .unwrap()
                .is_none()
        );
    }
}
