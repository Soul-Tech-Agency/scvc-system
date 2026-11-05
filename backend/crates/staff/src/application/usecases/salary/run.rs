use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, CallerKind, UseCaseError};
use uuid::Uuid;

use crate::application::ports::clock::Clock;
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
    pub failed: usize,
}

pub struct LaunchSalariesResponse {
    pub data: LaunchRunCounts,
}

/// The daily job (Decision 4): for each employee with a salary, one transaction that
/// launches the missing months of the window, asks again the rejected ones (daily) and
/// the requests stuck for a day (E1-L4). One employee's failure doesn't stop the run.
pub struct LaunchSalariesUseCase {
    ledger: Arc<dyn SalaryLedgerRepository>,
    clock: Arc<dyn Clock>,
}

impl LaunchSalariesUseCase {
    pub fn new(ledger: Arc<dyn SalaryLedgerRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { ledger, clock }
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
        let command = LedgerCommand::Job { today };
        let mut counts = LaunchRunCounts::default();
        for company_id in self.ledger.companies().await? {
            let actor = Actor::system(caller.request_id(), company_id);
            let employees = self
                .ledger
                .employees_to_launch(company_id, Month::of(today))
                .await?;
            counts.companies += 1;
            for employee_id in employees {
                counts.employees += 1;
                match self
                    .ledger
                    .apply(company_id, employee_id, &command, &actor, now)
                    .await
                {
                    Ok(Some(effects)) => {
                        counts.launched += effects.inserted.len();
                        counts.retried += effects.retried;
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
            "failed": counts.failed,
        }));
        self.ledger.record_run(&action).await?;
        Ok(LaunchSalariesResponse { data: counts })
    }
}
