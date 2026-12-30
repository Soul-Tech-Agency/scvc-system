use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{access, months_with_payment, required_month};
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::employee::SalaryPorts;
use crate::application::usecases::{date_of, require_or_hide, rule};
use crate::enterprise::services::salary_ledger::LedgerCommand;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary::reference_month_for;
use crate::enterprise::value_objects::salary_stops::{SalaryStop, SalaryStops};
use crate::enterprise::value_objects::text::SALARY_STOP_REASON;

pub struct StopSalaryLaunchesRequest {
    pub employee_id: Uuid,
    /// The reference month, `yyyy-mm`.
    pub month: Option<String>,
    /// `false`: from `month` on, until the launches are resumed.
    pub only_this_month: bool,
    pub reason: Option<String>,
}

pub struct StopSalaryLaunchesResponse {
    pub data: SalaryStops,
    /// The reference months that leave Contas a pagar.
    pub canceled_months: Vec<Month>,
}

/// Stops launching the salary, for one month or from a month on (FOL F7, user 2026-12-29).
/// The employee stays active; a month with a payment stays in Contas a pagar.
pub struct StopSalaryLaunchesUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    salary: SalaryPorts,
}

impl StopSalaryLaunchesUseCase {
    pub fn new(employee_repository: Arc<dyn EmployeeRepository>, salary: SalaryPorts) -> Self {
        Self {
            employee_repository,
            salary,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: StopSalaryLaunchesRequest,
    ) -> Result<StopSalaryLaunchesResponse, UseCaseError> {
        let now = self.salary.now();
        require_or_hide(
            actor,
            "employee:read",
            self.employee_repository.as_ref(),
            date_of(now),
        )
        .await?;
        access::require_write(actor)?;

        let first = required_month(request.month.as_deref())?;
        let reason = SALARY_STOP_REASON.required(request.reason.as_deref())?;
        let employee = self
            .employee_repository
            .find_by_id(actor.company_id(), request.employee_id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        if employee.salary().is_none() {
            return Err(rule(
                "salary_not_set",
                "Este funcionário não tem salário lançado.",
            ));
        }
        let with_payment = months_with_payment(self.salary.finance.as_ref(), &employee).await?;
        let effects = self
            .salary
            .ledger
            .save(
                &employee,
                &[],
                &LedgerCommand::Stop {
                    stop: SalaryStop {
                        first,
                        last: request.only_this_month.then_some(first),
                        reason,
                    },
                    with_payment,
                },
                actor,
                now,
            )
            .await?;
        Ok(StopSalaryLaunchesResponse {
            data: effects.stops.unwrap_or_default(),
            canceled_months: effects
                .withdrawn_months
                .into_iter()
                .map(reference_month_for)
                .collect(),
        })
    }
}
