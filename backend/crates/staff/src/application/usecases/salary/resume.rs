use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{access, paid_reference_months, required_month};
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::employee::SalaryPorts;
use crate::application::usecases::{date_of, require_or_hide};
use crate::enterprise::entities::salary_launch::SalaryLaunch;
use crate::enterprise::services::salary_ledger::LedgerCommand;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary_stops::SalaryStops;

pub struct ResumeSalaryLaunchesRequest {
    pub employee_id: Uuid,
    /// The first reference month launched again, `yyyy-mm`.
    pub month: Option<String>,
}

pub struct ResumeSalaryLaunchesResponse {
    pub data: SalaryStops,
    /// The reference months launched now.
    pub launched_months: Vec<Month>,
}

/// Launches the salary again from a month on (FOL F7, user 2026-12-29); the stopped months
/// before it are never filled.
pub struct ResumeSalaryLaunchesUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    salary: SalaryPorts,
}

impl ResumeSalaryLaunchesUseCase {
    pub fn new(employee_repository: Arc<dyn EmployeeRepository>, salary: SalaryPorts) -> Self {
        Self {
            employee_repository,
            salary,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ResumeSalaryLaunchesRequest,
    ) -> Result<ResumeSalaryLaunchesResponse, UseCaseError> {
        let now = self.salary.now();
        let today = date_of(now);
        require_or_hide(
            actor,
            "employee:read",
            self.employee_repository.as_ref(),
            today,
        )
        .await?;
        access::require_write(actor)?;

        let first = required_month(request.month.as_deref())?;
        let employee = self
            .employee_repository
            .find_by_id(actor.company_id(), request.employee_id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        let paid = paid_reference_months(self.salary.finance.as_ref(), &employee, today).await?;
        let effects = self
            .salary
            .ledger
            .save(
                &employee,
                &[],
                &LedgerCommand::Resume { first, today, paid },
                actor,
                now,
            )
            .await?;
        Ok(ResumeSalaryLaunchesResponse {
            launched_months: effects
                .launched()
                .iter()
                .map(SalaryLaunch::reference_month)
                .collect(),
            data: effects.stops.unwrap_or_default(),
        })
    }
}
