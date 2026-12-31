use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::{Actor, Page, PageRequest, RepositoryError, UseCaseError, inbox, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::employee_repository::{
    EmployeeRow, LOCK_EMPLOYEE, insert_employee, update_employee, write_salary,
};
use super::termination_repository::publish_in;
use super::{INBOX, conflict, corrupt};
use crate::application::repositories::traits::salary_ledger_repository::{
    LedgerSummary, LedgerWrite, SalaryLedgerRepository,
};
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::salary_launch::{SalaryLaunch, SalaryLaunchRecord};
use crate::enterprise::services::salary_ledger::{LedgerCommand, LedgerEffects, decide};
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary_history::SalaryHistory;
use crate::enterprise::value_objects::salary_stops::{SalaryStop, SalaryStops};

macro_rules! select_launches {
    () => {
        "SELECT id, company_id, employee_id, due_month, reference_month, amount, due_on,
                category_id, status, rejection_code, employee_payment_id, title_id, attempts,
                last_requested_at, withdrawal_requested_at, pending_amount, amount_change_id,
                worked_days, pending_worked_days, scheduled_amount, stopped, version, created_at
         FROM staff.salary_launches"
    };
}

#[derive(sqlx::FromRow)]
struct LaunchRow {
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    due_month: NaiveDate,
    reference_month: NaiveDate,
    amount: i64,
    due_on: NaiveDate,
    category_id: Uuid,
    status: String,
    rejection_code: Option<String>,
    employee_payment_id: Option<Uuid>,
    title_id: Option<Uuid>,
    attempts: i32,
    last_requested_at: DateTime<Utc>,
    withdrawal_requested_at: Option<DateTime<Utc>>,
    pending_amount: Option<i64>,
    amount_change_id: Option<Uuid>,
    worked_days: Option<i16>,
    pending_worked_days: Option<i16>,
    scheduled_amount: Option<i64>,
    stopped: bool,
    version: i64,
    created_at: DateTime<Utc>,
}

impl LaunchRow {
    fn into_launch(self) -> Result<SalaryLaunch, RepositoryError> {
        SalaryLaunch::restore(SalaryLaunchRecord {
            id: self.id,
            company_id: self.company_id,
            employee_id: self.employee_id,
            due_month: self.due_month,
            reference_month: self.reference_month,
            amount: self.amount,
            due_on: self.due_on,
            category_id: self.category_id,
            status: self.status,
            rejection_code: self.rejection_code,
            employee_payment_id: self.employee_payment_id,
            title_id: self.title_id,
            attempts: self.attempts,
            last_requested_at: self.last_requested_at,
            withdrawal_requested_at: self.withdrawal_requested_at,
            pending_amount: self.pending_amount,
            amount_change_id: self.amount_change_id,
            worked_days: self.worked_days,
            pending_worked_days: self.pending_worked_days,
            scheduled_amount: self.scheduled_amount,
            stopped: self.stopped,
            version: self.version,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

fn launches(rows: Vec<LaunchRow>) -> Result<Vec<SalaryLaunch>, RepositoryError> {
    rows.into_iter().map(LaunchRow::into_launch).collect()
}

/// The employee's ledger rows, locked; called after the employee row is locked.
async fn lock_rows(
    conn: &mut PgConnection,
    company_id: Uuid,
    employee_id: Uuid,
) -> Result<Vec<SalaryLaunch>, RepositoryError> {
    launches(
        sqlx::query_as::<_, LaunchRow>(concat!(
            select_launches!(),
            " WHERE company_id = $1 AND employee_id = $2 ORDER BY due_month, created_at, id
              FOR UPDATE"
        ))
        .bind(company_id)
        .bind(employee_id)
        .fetch_all(&mut *conn)
        .await?,
    )
}

pub(crate) async fn lock_employee_any(
    conn: &mut PgConnection,
    company_id: Uuid,
    employee_id: Uuid,
) -> Result<Option<Employee>, RepositoryError> {
    sqlx::query_as::<_, EmployeeRow>(LOCK_EMPLOYEE)
        .bind(employee_id)
        .bind(company_id)
        .fetch_optional(&mut *conn)
        .await?
        .map(EmployeeRow::into_employee)
        .transpose()
}

/// The partner's employees, removed or not, locked in id order with their terms.
pub(super) async fn lock_partner_employees(
    conn: &mut PgConnection,
    company_id: Uuid,
    partner_id: Uuid,
) -> Result<Vec<Employee>, RepositoryError> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM staff.employees WHERE company_id = $1 AND partner_id = $2 ORDER BY id",
    )
    .bind(company_id)
    .bind(partner_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut employees = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(employee) = lock_employee_any(conn, company_id, id).await? {
            employees.push(employee);
        }
    }
    Ok(employees)
}

/// The months the person's other records launched, are withdrawing, or kept as paid. Read
/// without a lock: the answer that changes one asks the waiting months again (`answer_in`).
async fn held_elsewhere(
    conn: &mut PgConnection,
    employee: &Employee,
) -> Result<Vec<SalaryLaunch>, RepositoryError> {
    launches(
        sqlx::query_as::<_, LaunchRow>(concat!(
            select_launches!(),
            " WHERE company_id = $1 AND employee_id <> $2
                AND employee_id IN (SELECT id FROM staff.employees
                                    WHERE company_id = $1 AND partner_id = $3)
                AND (status IN ('launched', 'withdrawing', 'kept')
                     OR (status = 'requested' AND withdrawal_requested_at IS NOT NULL))
              ORDER BY due_month, created_at, id"
        ))
        .bind(employee.company_id())
        .bind(employee.id())
        .bind(employee.partner_id())
        .fetch_all(&mut *conn)
        .await?,
    )
}

async fn insert_launch(
    conn: &mut PgConnection,
    launch: &SalaryLaunch,
) -> Result<(), RepositoryError> {
    let inserted: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO staff.salary_launches
           (id, company_id, employee_id, due_month, reference_month, amount, due_on, category_id,
            status, rejection_code, employee_payment_id, title_id, attempts, last_requested_at,
            withdrawal_requested_at, version, created_at, worked_days)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)
         ON CONFLICT (company_id, employee_id, due_month) WHERE status <> 'withdrawn' DO NOTHING
         RETURNING id",
    )
    .bind(launch.id())
    .bind(launch.company_id())
    .bind(launch.employee_id())
    .bind(launch.due_month().first_day())
    .bind(launch.reference_month().first_day())
    .bind(launch.amount())
    .bind(launch.due_on())
    .bind(launch.category_id())
    .bind(launch.status().as_str())
    .bind(launch.rejection_code())
    .bind(launch.employee_payment_id())
    .bind(launch.title_id())
    .bind(launch.attempts())
    .bind(launch.last_requested_at())
    .bind(launch.withdrawal_requested_at())
    .bind(launch.version())
    .bind(launch.created_at())
    .bind(launch.worked_days())
    .fetch_optional(&mut *conn)
    .await?;
    // Under the employee row's lock nobody else inserts this month: a conflict here is a
    // broken invariant, never a silent skip (E1-L3).
    inserted
        .map(|_| ())
        .ok_or_else(|| conflict("salary_launches_month_key"))
}

/// Every write bumps the version (E1-M1); 0 rows is an error, never a success.
async fn update_launch(
    conn: &mut PgConnection,
    launch: &SalaryLaunch,
) -> Result<(), RepositoryError> {
    let updated = sqlx::query(
        "UPDATE staff.salary_launches
         SET amount = $3, due_on = $4, category_id = $5, status = $6, rejection_code = $7,
             employee_payment_id = $8, title_id = $9, attempts = $10, last_requested_at = $11,
             withdrawal_requested_at = $12, pending_amount = $14, amount_change_id = $15,
             worked_days = $16, scheduled_amount = $17, pending_worked_days = $18,
             stopped = $19, version = version + 1
         WHERE id = $1 AND company_id = $2 AND version = $13",
    )
    .bind(launch.id())
    .bind(launch.company_id())
    .bind(launch.amount())
    .bind(launch.due_on())
    .bind(launch.category_id())
    .bind(launch.status().as_str())
    .bind(launch.rejection_code())
    .bind(launch.employee_payment_id())
    .bind(launch.title_id())
    .bind(launch.attempts())
    .bind(launch.last_requested_at())
    .bind(launch.withdrawal_requested_at())
    .bind(launch.version())
    .bind(launch.pending_amount())
    .bind(launch.amount_change_id())
    .bind(launch.worked_days())
    .bind(launch.scheduled_amount())
    .bind(launch.pending_worked_days())
    .bind(launch.stopped())
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() != 1 {
        return Err(conflict("staff.salary_launches"));
    }
    Ok(())
}

/// The amounts that applied before the employee's raises (#74 S3).
pub(super) async fn load_history(
    conn: &mut PgConnection,
    company_id: Uuid,
    employee_id: Uuid,
) -> Result<SalaryHistory, RepositoryError> {
    let rows: Vec<(NaiveDate, i64)> = sqlx::query_as(
        "SELECT until_reference_month, amount FROM staff.employee_salary_history
         WHERE company_id = $1 AND employee_id = $2 ORDER BY until_reference_month",
    )
    .bind(company_id)
    .bind(employee_id)
    .fetch_all(&mut *conn)
    .await?;
    let rows = rows
        .into_iter()
        .map(|(until, amount)| Ok((Month::restore(until).map_err(corrupt)?, amount)))
        .collect::<Result<Vec<_>, RepositoryError>>()?;
    Ok(SalaryHistory::new(rows))
}

/// Replaces the employee's history by the one a raise computed, under his row's lock.
async fn write_history(
    conn: &mut PgConnection,
    employee: &Employee,
    history: &SalaryHistory,
    now: DateTime<Utc>,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "DELETE FROM staff.employee_salary_history WHERE company_id = $1 AND employee_id = $2",
    )
    .bind(employee.company_id())
    .bind(employee.id())
    .execute(&mut *conn)
    .await?;
    for (until, amount) in history.rows() {
        sqlx::query(
            "INSERT INTO staff.employee_salary_history
               (employee_id, company_id, until_reference_month, amount, created_at)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(employee.id())
        .bind(employee.company_id())
        .bind(until.first_day())
        .bind(amount)
        .bind(now)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// The months the employee's launches are stopped for (FOL F7).
async fn load_stops(
    conn: &mut PgConnection,
    company_id: Uuid,
    employee_id: Uuid,
) -> Result<SalaryStops, RepositoryError> {
    let rows: Vec<(NaiveDate, Option<NaiveDate>, String)> = sqlx::query_as(
        "SELECT first_month, last_month, reason FROM staff.salary_stops
         WHERE company_id = $1 AND employee_id = $2 ORDER BY first_month",
    )
    .bind(company_id)
    .bind(employee_id)
    .fetch_all(&mut *conn)
    .await?;
    let rows = rows
        .into_iter()
        .map(|(first, last, reason)| {
            Ok(SalaryStop {
                first: Month::restore(first).map_err(corrupt)?,
                last: last.map(Month::restore).transpose().map_err(corrupt)?,
                reason,
            })
        })
        .collect::<Result<Vec<_>, RepositoryError>>()?;
    Ok(SalaryStops::new(rows))
}

/// Replaces the employee's stops by the ones a stop or a resume left, under his row's lock.
async fn write_stops(
    conn: &mut PgConnection,
    employee: &Employee,
    stops: &SalaryStops,
) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM staff.salary_stops WHERE company_id = $1 AND employee_id = $2")
        .bind(employee.company_id())
        .bind(employee.id())
        .execute(&mut *conn)
        .await?;
    for stop in stops.rows() {
        sqlx::query(
            "INSERT INTO staff.salary_stops
               (employee_id, company_id, first_month, last_month, reason)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(employee.id())
        .bind(employee.company_id())
        .bind(stop.first.first_day())
        .bind(stop.last.map(Month::first_day))
        .bind(&stop.reason)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Locks the rows, decides, writes the rows, the audit and the events.
pub(super) async fn run(
    conn: &mut PgConnection,
    employee: &Employee,
    actions: &[ActionPerformed],
    command: &LedgerCommand,
    origin: &Actor,
    now: DateTime<Utc>,
) -> Result<LedgerEffects, UseCaseError> {
    let mut rows = lock_rows(conn, employee.company_id(), employee.id()).await?;
    rows.extend(held_elsewhere(conn, employee).await?);
    let history = load_history(conn, employee.company_id(), employee.id()).await?;
    let stops = load_stops(conn, employee.company_id(), employee.id()).await?;
    let effects = decide(employee, &rows, &history, &stops, command, origin, now)?;
    if let Some(changed) = &effects.stops {
        write_stops(conn, employee, changed).await?;
    }
    if let Some(changed) = &effects.history {
        write_history(conn, employee, changed, now).await?;
    }
    for launch in &effects.changed {
        update_launch(conn, launch).await?;
    }
    for launch in &effects.inserted {
        insert_launch(conn, launch).await?;
    }
    let envelopes: Vec<EventEnvelope> = actions
        .iter()
        .chain(&effects.actions)
        .map(ActionPerformed::envelope)
        .chain(effects.events.iter().cloned())
        .collect();
    outbox::enqueue_events(conn, &envelopes).await?;
    Ok(effects)
}

/// For callers that answer `RepositoryError` (the job, finance's answers, purges): a
/// domain refusal there is a broken invariant, an error to redeliver or log.
pub(super) fn into_repository(error: UseCaseError) -> RepositoryError {
    match error {
        UseCaseError::Repository(error) => error,
        other => RepositoryError::Unexpected(Box::new(other)),
    }
}

pub struct PgSalaryLedgerRepository {
    pool: PgPool,
}

impl PgSalaryLedgerRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// The body of [`SalaryLedgerRepository::save`] on a transaction the caller owns (the
/// two-connection tests hold it open).
pub(crate) async fn save_in(
    conn: &mut PgConnection,
    employee: &Employee,
    actions: &[ActionPerformed],
    command: &LedgerCommand,
    origin: &Actor,
    now: DateTime<Utc>,
) -> Result<LedgerEffects, UseCaseError> {
    update_employee(conn, employee).await?;
    write_salary(conn, employee, now).await?;
    let effects = run(conn, employee, actions, command, origin, now).await?;
    publish_in(conn, employee.company_id(), employee.id(), origin, now).await?;
    Ok(effects)
}

/// The body of [`SalaryLedgerRepository::answer`] on a transaction the caller owns. The person's
/// records are locked in id order, then the ones with a month waiting for this answer ask again.
pub(crate) async fn answer_in(
    conn: &mut PgConnection,
    company_id: Uuid,
    command: &LedgerCommand,
    origin: &Actor,
    now: DateTime<Utc>,
    entry: &InboxEntry,
) -> Result<bool, RepositoryError> {
    if !inbox::record(conn, INBOX, entry).await? {
        return Ok(false);
    }
    let Some(launch_id) = command.launch_id() else {
        return Ok(false);
    };
    let found: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT e.id, e.partner_id FROM staff.salary_launches l
         JOIN staff.employees e ON e.id = l.employee_id AND e.company_id = l.company_id
         WHERE l.company_id = $1 AND l.id = $2",
    )
    .bind(company_id)
    .bind(launch_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((employee_id, partner_id)) = found else {
        return Ok(false);
    };
    let records = lock_partner_employees(conn, company_id, partner_id).await?;
    let Some(employee) = records.iter().find(|record| record.id() == employee_id) else {
        return Ok(false);
    };
    let effects = run(conn, employee, &[], command, origin, now)
        .await
        .map_err(into_repository)?;
    for record in records.iter().filter(|record| record.id() != employee_id) {
        run(conn, record, &[], &LedgerCommand::AskWaiting, origin, now)
            .await
            .map_err(into_repository)?;
    }
    Ok(!effects.is_empty())
}

#[async_trait]
impl SalaryLedgerRepository for PgSalaryLedgerRepository {
    async fn register(
        &self,
        employee: &Employee,
        actions: &[ActionPerformed],
        command: &LedgerCommand,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<LedgerEffects, UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        insert_employee(&mut tx, employee).await?;
        write_salary(&mut tx, employee, now).await?;
        let effects = run(&mut tx, employee, actions, command, origin, now).await?;
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(effects)
    }

    async fn save(
        &self,
        employee: &Employee,
        actions: &[ActionPerformed],
        command: &LedgerCommand,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<LedgerEffects, UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        let effects = save_in(&mut tx, employee, actions, command, origin, now).await?;
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(effects)
    }

    async fn change_kind(
        &self,
        ended: LedgerWrite<'_>,
        started: LedgerWrite<'_>,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<(LedgerEffects, LedgerEffects), UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        update_employee(&mut tx, ended.employee).await?;
        write_salary(&mut tx, ended.employee, now).await?;
        insert_employee(&mut tx, started.employee).await?;
        write_salary(&mut tx, started.employee, now).await?;
        let withdrawn = run(
            &mut tx,
            ended.employee,
            ended.actions,
            ended.command,
            origin,
            now,
        )
        .await?;
        let launched = run(
            &mut tx,
            started.employee,
            started.actions,
            started.command,
            origin,
            now,
        )
        .await?;
        publish_in(
            &mut tx,
            ended.employee.company_id(),
            ended.employee.id(),
            origin,
            now,
        )
        .await?;
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok((withdrawn, launched))
    }

    async fn apply(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        command: &LedgerCommand,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<Option<LedgerEffects>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let Some(employee) = lock_employee_any(&mut tx, company_id, employee_id).await? else {
            tx.commit().await?;
            return Ok(None);
        };
        let effects = run(&mut tx, &employee, &[], command, origin, now)
            .await
            .map_err(into_repository)?;
        tx.commit().await?;
        Ok(Some(effects))
    }

    async fn answer(
        &self,
        company_id: Uuid,
        command: &LedgerCommand,
        origin: &Actor,
        now: DateTime<Utc>,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let applied = answer_in(&mut tx, company_id, command, origin, now, entry).await?;
        tx.commit().await?;
        Ok(applied)
    }

    async fn find_launch(
        &self,
        company_id: Uuid,
        launch_id: Uuid,
    ) -> Result<Option<SalaryLaunch>, RepositoryError> {
        let row = sqlx::query_as::<_, LaunchRow>(concat!(
            select_launches!(),
            " WHERE company_id = $1 AND id = $2"
        ))
        .bind(company_id)
        .bind(launch_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(launches(row.into_iter().collect())?.pop())
    }

    async fn launched(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        from: Month,
    ) -> Result<Vec<SalaryLaunch>, RepositoryError> {
        let rows = sqlx::query_as::<_, LaunchRow>(concat!(
            select_launches!(),
            " WHERE company_id = $1 AND employee_id = $2 AND status = 'launched'
                AND due_month >= $3
              ORDER BY due_month"
        ))
        .bind(company_id)
        .bind(employee_id)
        .bind(from.first_day())
        .fetch_all(&self.pool)
        .await?;
        launches(rows)
    }

    async fn launches(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<SalaryLaunch>, RepositoryError> {
        let rows = sqlx::query_as::<_, LaunchRow>(concat!(
            select_launches!(),
            " WHERE company_id = $1 AND employee_id = $2
              ORDER BY due_month DESC, created_at DESC, id DESC LIMIT $3 OFFSET $4"
        ))
        .bind(company_id)
        .bind(employee_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM staff.salary_launches WHERE company_id = $1 AND employee_id = $2",
        )
        .bind(company_id)
        .bind(employee_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page {
            items: launches(rows)?,
            total,
        })
    }

    async fn stops(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<SalaryStops, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        load_stops(&mut conn, company_id, employee_id).await
    }

    async fn held_months(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Vec<Month>, RepositoryError> {
        let months: Vec<NaiveDate> = sqlx::query_scalar(
            "SELECT due_month FROM staff.salary_launches
             WHERE company_id = $1 AND employee_id = $2 AND status <> 'withdrawn'
             ORDER BY due_month",
        )
        .bind(company_id)
        .bind(employee_id)
        .fetch_all(&self.pool)
        .await?;
        months
            .into_iter()
            .map(|month| Month::restore(month).map_err(corrupt))
            .collect()
    }

    async fn summary(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<LedgerSummary, RepositoryError> {
        let (rows, blocking): (i64, i64) = sqlx::query_as(
            "SELECT count(*),
                    count(*) FILTER (WHERE status IN ('requested', 'launched', 'withdrawing'))
             FROM staff.salary_launches WHERE company_id = $1 AND employee_id = $2",
        )
        .bind(company_id)
        .bind(employee_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(LedgerSummary { rows, blocking })
    }

    async fn companies(&self) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT company_id FROM staff.employee_salaries
             UNION
             SELECT company_id FROM staff.salary_launches
             WHERE status IN ('requested', 'rejected', 'withdrawing')
                OR (rejection_code = 'period_closed' AND pending_amount IS NOT NULL)
             ORDER BY company_id",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    async fn employees_to_launch(
        &self,
        company_id: Uuid,
        current_month: Month,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT e.id FROM staff.employee_salaries s
             JOIN staff.employees e ON e.id = s.employee_id AND e.company_id = s.company_id
             WHERE s.company_id = $1 AND e.deleted_at IS NULL
               AND (e.terminated_on IS NULL OR e.terminated_on >= $2)
             UNION
             SELECT employee_id FROM staff.salary_launches
             WHERE company_id = $1
               AND (status IN ('requested', 'rejected', 'withdrawing')
                    OR (rejection_code = 'period_closed' AND pending_amount IS NOT NULL))
             ORDER BY 1",
        )
        .bind(company_id)
        .bind(current_month.previous().first_day())
        .fetch_all(&self.pool)
        .await?)
    }

    async fn record_run(&self, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        outbox::enqueue(&mut conn, action, &[]).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
