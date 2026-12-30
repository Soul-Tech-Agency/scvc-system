use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, Page, PageRequest, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::salary_launch::SalaryLaunch;
use crate::enterprise::services::salary_ledger::{LedgerCommand, LedgerEffects};
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary_stops::SalaryStops;

/// How a purge finds the employee's ledger (E1-M2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LedgerSummary {
    pub rows: i64,
    /// Rows `requested`, `launched` or `withdrawing`.
    pub blocking: i64,
}

/// One employee of a write with two: him, his audit and the command of his ledger.
#[derive(Clone, Copy)]
pub struct LedgerWrite<'a> {
    pub employee: &'a Employee,
    pub actions: &'a [ActionPerformed],
    pub command: &'a LedgerCommand,
}

/// Writes that touch an employee and his salary ledger in one transaction, always in
/// the order of Erratum 1, E1-M1: the employee row, then his ledger rows `FOR UPDATE`,
/// then [`crate::enterprise::services::salary_ledger::decide`].
#[async_trait]
pub trait SalaryLedgerRepository: Send + Sync {
    /// Inserts the employee and his terms, then applies `command`.
    async fn register(
        &self,
        employee: &Employee,
        actions: &[ActionPerformed],
        command: &LedgerCommand,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<LedgerEffects, UseCaseError>;

    /// A domain refusal of `decide` on the locked rows (an admission past a launched
    /// month, CR D1-L1) answers `UseCaseError::Domain` and writes nothing.
    /// Saves the employee (with the version read, as `EmployeeRepository::save`) and his
    /// terms, then applies `command` to the locked ledger. Ledger rows are written
    /// without an optimistic check: the employee row's lock is held.
    async fn save(
        &self,
        employee: &Employee,
        actions: &[ActionPerformed],
        command: &LedgerCommand,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<LedgerEffects, UseCaseError>;

    /// A change of kind (FOL F11), in one transaction: saves `ended` as `save` does and
    /// inserts `started` as `register` does. The termination is only published after the new
    /// record exists, which keeps the access. Answers the effects of both, in that order.
    async fn change_kind(
        &self,
        ended: LedgerWrite<'_>,
        started: LedgerWrite<'_>,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<(LedgerEffects, LedgerEffects), UseCaseError>;

    /// The job, per employee: locks him (`FOR NO KEY UPDATE`, removed or not) and applies
    /// `command`; `None` when he no longer exists.
    async fn apply(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        command: &LedgerCommand,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<Option<LedgerEffects>, RepositoryError>;

    /// A finance answer: records `inbox`, finds the launch by `(company_id, launch_id)`,
    /// locks its employee without the removal filter (N1), then the row, and applies
    /// `command`. A launch or employee that no longer exists (purged), or of another
    /// company, is acknowledged with no write (`Ok(false)`); an already processed event
    /// too. A ledger row whose versioned update hits 0 rows is an `Err` (redelivered).
    async fn answer(
        &self,
        company_id: Uuid,
        command: &LedgerCommand,
        origin: &Actor,
        now: DateTime<Utc>,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    /// One launch of the company by id, whatever its status; `None` when it doesn't exist
    /// (a purge deleted it) or belongs to another company.
    async fn find_launch(
        &self,
        company_id: Uuid,
        launch_id: Uuid,
    ) -> Result<Option<SalaryLaunch>, RepositoryError>;

    /// The employee's rows in status `launched` with a due month from `from` on, whose
    /// payables finance has registered (the daily job asks finance which of them are
    /// settled, AC-42; an older settled month can no longer produce a candidate).
    async fn launched(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        from: Month,
    ) -> Result<Vec<SalaryLaunch>, RepositoryError>;

    /// Newest due month first.
    async fn launches(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<SalaryLaunch>, RepositoryError>;

    /// The months the employee's launches are stopped for (FOL F7).
    async fn stops(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<SalaryStops, RepositoryError>;

    /// The months that hold their key (every status but `withdrawn`).
    async fn held_months(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Vec<Month>, RepositoryError>;

    async fn summary(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<LedgerSummary, RepositoryError>;

    /// Companies with a salary set, or with a month `requested`, `rejected`, `withdrawing` or whose
    /// new amount a closed month holds.
    async fn companies(&self) -> Result<Vec<Uuid>, RepositoryError>;

    /// Employees of the company with a salary, not removed, not terminated before the
    /// month before `current_month` (E1-L2), and every employee with a month `requested`
    /// `rejected` or `withdrawing`, or with a new amount held by a closed month, removed or long
    /// terminated included (DB L2, QA L-1, L-2).
    async fn employees_to_launch(
        &self,
        company_id: Uuid,
        current_month: Month,
    ) -> Result<Vec<Uuid>, RepositoryError>;

    async fn record_run(&self, action: &ActionPerformed) -> Result<(), RepositoryError>;
}
