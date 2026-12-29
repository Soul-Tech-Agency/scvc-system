use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{access, pending_is_a_conflict};
use crate::application::ports::finance_directory::DirectorySalaryPayment;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::employee::SalaryPorts;
use crate::application::usecases::{date_of, require_or_hide, rule};
use crate::enterprise::entities::salary_launch::{SalaryLaunch, launch_not_editable};
use crate::enterprise::services::salary_ledger::LedgerCommand;
use crate::enterprise::value_objects::salary::edited_amount;
use crate::enterprise::value_objects::text::SALARY_EDIT_REASON;

pub struct EditSalaryLaunchAmountRequest {
    pub employee_id: Uuid,
    pub launch_id: Uuid,
    /// Cents.
    pub amount: Option<i64>,
    pub reason: Option<String>,
}

pub struct EditSalaryLaunchAmountResponse {
    /// The month, with the new amount pending until finance answers.
    pub data: SalaryLaunch,
    pub payment: Option<DirectorySalaryPayment>,
}

/// Edits the amount of one launched month with no settlement, the last one of a terminated
/// employee included (FOL F2, user 2026-12-29).
pub struct EditSalaryLaunchAmountUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    salary: SalaryPorts,
}

impl EditSalaryLaunchAmountUseCase {
    pub fn new(employee_repository: Arc<dyn EmployeeRepository>, salary: SalaryPorts) -> Self {
        Self {
            employee_repository,
            salary,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: EditSalaryLaunchAmountRequest,
    ) -> Result<EditSalaryLaunchAmountResponse, UseCaseError> {
        let now = self.salary.now();
        require_or_hide(
            actor,
            "employee:read",
            self.employee_repository.as_ref(),
            date_of(now),
        )
        .await?;
        access::require_write(actor)?;

        let amount = edited_amount(request.amount)?;
        let reason = SALARY_EDIT_REASON.required(request.reason.as_deref())?;
        let employee = self
            .employee_repository
            .find_by_id(actor.company_id(), request.employee_id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        let launch = self
            .find(actor, request.launch_id)
            .await?
            .filter(|launch| launch.employee_id() == employee.id())
            .ok_or(UseCaseError::NotFound("salary_launch"))?;
        let payment = self
            .salary
            .finance
            .salary_payments(actor.company_id(), &[launch.id()])
            .await?
            .remove(&launch.id());
        if let Some(payment) = &payment {
            check_open(payment)?;
        }

        self.salary
            .ledger
            .save(
                &employee,
                &[],
                &LedgerCommand::EditAmount {
                    launch_id: launch.id(),
                    amount,
                    reason,
                },
                actor,
                now,
            )
            .await
            .map_err(pending_is_a_conflict)?;
        let data = self
            .find(actor, launch.id())
            .await?
            .ok_or(UseCaseError::NotFound("salary_launch"))?;
        Ok(EditSalaryLaunchAmountResponse { data, payment })
    }

    async fn find(
        &self,
        actor: &Actor,
        launch_id: Uuid,
    ) -> Result<Option<SalaryLaunch>, UseCaseError> {
        Ok(self
            .salary
            .ledger
            .find_launch(actor.company_id(), launch_id)
            .await?)
    }
}

/// Only a payable with no settlement changes amount; finance refuses the rest too.
fn check_open(payment: &DirectorySalaryPayment) -> Result<(), UseCaseError> {
    match (
        payment.payment_status.as_str(),
        payment.title_status.as_deref(),
    ) {
        ("registered", Some("open")) => Ok(()),
        ("registered", Some(_)) => Err(rule(
            "salary_launch_settled",
            "Este salário já tem pagamento registrado, então o valor não muda mais. Para pagar a mais, registre um pagamento ao funcionário.",
        )),
        _ => Err(launch_not_editable().into()),
    }
}
