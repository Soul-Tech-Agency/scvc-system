use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, CallerKind, UseCaseError};
use uuid::Uuid;

use super::paid_reference_months;
use crate::application::ports::clock::Clock;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::salary_ledger_repository::SalaryLedgerRepository;
use crate::enterprise::services::salary_ledger::LedgerCommand;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::month::Month;

pub struct LaunchSalariesRequest;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LaunchRunCounts {
    pub companies: usize,
    pub employees: usize,
    pub launched: usize,
    pub retried: usize,
    pub skipped_paid: usize,
    pub failed: usize,
}

pub struct LaunchSalariesResponse {
    pub data: LaunchRunCounts,
}

/// The daily job (Decision 4): for each employee with a salary, one transaction that
/// launches the missing months of the window, asks again the rejected ones (daily) and
/// the requests stuck for a day (E1-L4). A month whose reference month already has a
/// registered `Salário` in finance is not launched (AC-33); the port is read per employee
/// before his transaction. One employee's failure doesn't stop the run. A removed company
/// gets no scheduled work: the run skips it, the resend of stuck requests and the retry of
/// rejected ones included (ADR 0015 Change 1); its rows go with `CompanyPurged`.
pub struct LaunchSalariesUseCase {
    ledger: Arc<dyn SalaryLedgerRepository>,
    employees: Arc<dyn EmployeeRepository>,
    finance: Arc<dyn FinanceDirectory>,
    companies: Arc<dyn CompanyDirectory>,
    clock: Arc<dyn Clock>,
}

impl LaunchSalariesUseCase {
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
        caller: &Caller,
        _request: LaunchSalariesRequest,
    ) -> Result<LaunchSalariesResponse, UseCaseError> {
        if *caller.kind() != CallerKind::System {
            return Err(UseCaseError::Forbidden("system"));
        }
        let now = self.clock.now();
        let today = date_of(now);
        let mut counts = LaunchRunCounts::default();
        for company_id in self.ledger.companies().await? {
            if self.companies.find(company_id).await?.is_none() {
                continue;
            }
            let actor = Actor::system(caller.request_id(), company_id);
            let employees = self
                .ledger
                .employees_to_launch(company_id, Month::of(today))
                .await?;
            counts.companies += 1;
            for employee_id in employees {
                counts.employees += 1;
                let paid = match self.paid_months(company_id, employee_id, today).await {
                    Ok(paid) => paid,
                    Err(error) => {
                        counts.failed += 1;
                        tracing::error!(
                            %company_id,
                            %employee_id,
                            error = %error,
                            "salary guard could not read finance for one employee"
                        );
                        continue;
                    }
                };
                let command = LedgerCommand::Job { today, paid };
                match self
                    .ledger
                    .apply(company_id, employee_id, &command, &actor, now)
                    .await
                {
                    Ok(Some(effects)) => {
                        counts.launched += effects.inserted.len();
                        counts.retried += effects.retried;
                        counts.skipped_paid += effects.skipped_paid;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        counts.failed += 1;
                        tracing::error!(
                            %company_id,
                            %employee_id,
                            error = %error,
                            "salary launch failed for one employee"
                        );
                    }
                }
            }
        }
        let action = ActionPerformed::new(
            caller,
            "staff.salary_launch_run",
            "salary_launch_run",
            Uuid::now_v7(),
        )
        .after(json!({
            "companies": counts.companies,
            "employees": counts.employees,
            "launched": counts.launched,
            "retried": counts.retried,
            "skipped_paid": counts.skipped_paid,
            "failed": counts.failed,
        }));
        self.ledger.record_run(&action).await?;
        Ok(LaunchSalariesResponse { data: counts })
    }

    /// An employee that no longer exists or has no terms to schedule has nothing to guard.
    async fn paid_months(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        today: chrono::NaiveDate,
    ) -> Result<BTreeSet<Month>, UseCaseError> {
        match self.employees.find_by_id(company_id, employee_id).await? {
            Some(employee) => paid_reference_months(self.finance.as_ref(), &employee, today).await,
            None => Ok(BTreeSet::new()),
        }
    }
}
