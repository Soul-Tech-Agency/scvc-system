use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::clock::Clock;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::salary_ledger_repository::SalaryLedgerRepository;
use crate::application::usecases::require_system;
use crate::enterprise::services::salary_ledger::LedgerCommand;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary::reference_month_for;

pub struct LaunchOnSettlementRequest {
    pub launch_id: Uuid,
    pub inbox: InboxEntry,
}

pub struct LaunchOnSettlementResponse {
    /// `false` when nothing was written: the company is removed, the launch (or its
    /// employee) no longer exists, the event was already processed, or both months were
    /// already there or out of bounds.
    pub data: bool,
}

/// `ScheduledSalarySettled` (ADR 0015 Change 1, S2): finance settled a launch's payable in
/// full, so the two due months after it are launched at once, within the cap of the current
/// month + 2 (AC-37, AC-39). The effect is an ensure: a repeated event, or a re-settlement
/// after a reversal, inserts nothing (AC-41). The month turn still launches the floor (AC-40).
pub struct LaunchOnSettlementUseCase {
    ledger: Arc<dyn SalaryLedgerRepository>,
    employees: Arc<dyn EmployeeRepository>,
    finance: Arc<dyn FinanceDirectory>,
    companies: Arc<dyn CompanyDirectory>,
    clock: Arc<dyn Clock>,
}

impl LaunchOnSettlementUseCase {
    pub fn new(
        ledger: Arc<dyn SalaryLedgerRepository>,
        employees: Arc<dyn EmployeeRepository>,
        finance: Arc<dyn FinanceDirectory>,
        companies: Arc<dyn CompanyDirectory>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            ledger,
            employees,
            finance,
            companies,
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: LaunchOnSettlementRequest,
    ) -> Result<LaunchOnSettlementResponse, UseCaseError> {
        require_system(actor)?;
        let company_id = actor.company_id();
        // A removed company gets no scheduled work.
        if self.companies.find(company_id).await?.is_none() {
            return Ok(LaunchOnSettlementResponse { data: false });
        }
        let Some(launch) = self
            .ledger
            .find_launch(company_id, request.launch_id)
            .await?
        else {
            return Ok(LaunchOnSettlementResponse { data: false });
        };
        let now = self.clock.now();
        let today = date_of(now);
        let paid = self
            .paid_months(company_id, launch.employee_id(), launch.due_month(), today)
            .await?;
        let applied = self
            .ledger
            .answer(
                company_id,
                &LedgerCommand::Settled {
                    launch_id: request.launch_id,
                    today,
                    paid,
                },
                actor,
                now,
                &request.inbox,
            )
            .await?;
        Ok(LaunchOnSettlementResponse { data: applied })
    }

    /// The reference months of the two candidates within the cap that finance already pays
    /// by hand (AC-33), read before the transaction (E5-4). An employee that no longer
    /// exists, or has been removed, has nothing to launch and nothing to guard.
    async fn paid_months(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        settled: Month,
        today: chrono::NaiveDate,
    ) -> Result<BTreeSet<Month>, UseCaseError> {
        let Some(employee) = self.employees.find_by_id(company_id, employee_id).await? else {
            return Ok(BTreeSet::new());
        };
        let cap = Month::of(today).next().next();
        let references: Vec<Month> = [settled.next(), settled.next().next()]
            .into_iter()
            .filter(|month| *month <= cap)
            .map(reference_month_for)
            .collect();
        if references.is_empty() {
            return Ok(BTreeSet::new());
        }
        let days: Vec<chrono::NaiveDate> =
            references.iter().map(|month| month.first_day()).collect();
        let found = self
            .finance
            .salary_payment_months(company_id, &[employee.partner_id()], &days)
            .await?;
        Ok(references
            .into_iter()
            .filter(|month| found.contains(&(employee.partner_id(), month.first_day())))
            .collect())
    }
}
