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
use crate::enterprise::entities::salary_launch::SalaryLaunch;
use crate::enterprise::services::salary_ledger::LedgerCommand;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary::reference_month_for;

pub struct LaunchSalariesRequest;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LaunchRunCounts {
    pub companies: usize,
    pub employees: usize,
    pub launched: usize,
    pub retried: usize,
    pub skipped_paid: usize,
    /// Months launched after a month settled in full (AC-42).
    pub ensured_on_settlement: usize,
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
            match self.companies.find(company_id).await {
                Ok(Some(_)) => {}
                Ok(None) => continue,
                Err(error) => {
                    counts.failed += 1;
                    tracing::error!(
                        %company_id,
                        error = %error,
                        "salary launch could not read one company"
                    );
                    continue;
                }
            }
            let actor = Actor::system(caller.request_id(), company_id);
            let employees = self
                .ledger
                .employees_to_launch(company_id, Month::of(today))
                .await?;
            counts.companies += 1;
            for employee_id in employees {
                counts.employees += 1;
                let reads = match self.reads(company_id, employee_id, today).await {
                    Ok(reads) => reads,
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
                let (paid, settled) = reads;
                let command = LedgerCommand::Job {
                    today,
                    paid,
                    settled,
                };
                match self
                    .ledger
                    .apply(company_id, employee_id, &command, &actor, now)
                    .await
                {
                    Ok(Some(effects)) => {
                        counts.launched += effects.inserted.len();
                        counts.retried += effects.retried;
                        counts.skipped_paid += effects.skipped_paid;
                        counts.ensured_on_settlement += effects.ensured_on_settlement;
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
            "ensured_on_settlement": counts.ensured_on_settlement,
            "failed": counts.failed,
        }));
        self.ledger.record_run(&action).await?;
        Ok(LaunchSalariesResponse { data: counts })
    }

    /// Both reads of the employee's decision, before his transaction (E5-4): the reference
    /// months paid by hand (AC-33) and the due months of his launched rows that finance
    /// reports settled in full (AC-42). An employee that no longer exists or has no terms to
    /// schedule has nothing to guard.
    async fn reads(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        today: chrono::NaiveDate,
    ) -> Result<(BTreeSet<Month>, BTreeSet<Month>), UseCaseError> {
        let Some(employee) = self.employees.find_by_id(company_id, employee_id).await? else {
            return Ok((BTreeSet::new(), BTreeSet::new()));
        };
        let paid = paid_reference_months(self.finance.as_ref(), &employee, today).await?;
        if employee.salary().is_none() || employee.is_removed() {
            return Ok((paid, BTreeSet::new()));
        }
        let launched = self.ledger.launched(company_id, employee_id).await?;
        let ids: Vec<Uuid> = launched.iter().map(SalaryLaunch::id).collect();
        if ids.is_empty() {
            return Ok((paid, BTreeSet::new()));
        }
        let payments = self.finance.salary_payments(company_id, &ids).await?;
        let settled: BTreeSet<Month> = launched
            .iter()
            .filter(|launch| {
                payments.get(&launch.id()).is_some_and(|payment| {
                    payment.payment_status == "registered"
                        && payment.title_status.as_deref() == Some("settled")
                })
            })
            .map(SalaryLaunch::due_month)
            .collect();
        // The ensure may reach a month past the window (C + 2): guard those references too.
        let cap = Month::of(today).next().next();
        let extra: Vec<Month> = settled
            .iter()
            .flat_map(|month| [month.next(), month.next().next()])
            .filter(|month| *month <= cap)
            .map(reference_month_for)
            .filter(|reference| !paid.contains(reference))
            .collect();
        let mut paid = paid;
        if !extra.is_empty() {
            let days: Vec<chrono::NaiveDate> =
                extra.iter().map(|month| month.first_day()).collect();
            let found = self
                .finance
                .salary_payment_months(company_id, &[employee.partner_id()], &days)
                .await?;
            paid.extend(
                extra
                    .into_iter()
                    .filter(|month| found.contains(&(employee.partner_id(), month.first_day()))),
            );
        }
        Ok((paid, settled))
    }
}
