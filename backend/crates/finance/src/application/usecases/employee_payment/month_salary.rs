use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::scheduled_salary::RegisterScheduledSalaryUseCase;
use crate::application::ports::salary_launch_directory::SalaryLaunchDirectory;
use crate::application::repositories::traits::unit_of_work::SalaryMonthGuard;
use crate::application::usecases::not_charged::token::PreviewKey;
use crate::application::usecases::{Ports, Repositories, hides_pay, invalid, require_on_screen};
use crate::enterprise::entities::employee_payment::{
    EmployeePayment, EmployeePaymentDraft, EmployeePaymentOrigin,
};
use crate::enterprise::value_objects::calendar::parse_month;
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;

const ON_SCREEN: &str = "O salário do mês só pode ser consultado por uma pessoa na tela.";

pub struct MonthSalaryRequest {
    pub employee_id: Uuid,
    pub reference_month: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthSalary {
    /// The automatic salary of the month is still to come, and finance would take it now.
    pub will_launch: bool,
    pub has_advances: bool,
    /// What it would leave to pay, after its lines and the advances. `None` too when it won't come.
    pub left_amount: Option<i64>,
    /// The advances of the month, `None` for who may not see the pay.
    pub advances_amount: Option<i64>,
    /// What the registration compares with the month as it is then; `None` without a key.
    pub month_seen: Option<String>,
}

/// What the form asks before a Salário typed by hand is saved (#183, AC-19 and AC-20). It counts as
/// the launch does and saves nothing. No amount, nor how a typed one compares, is told to who has no
/// `employee_payment:read`: asking again and again would tell him the salary. The month is read
/// before the rest, so that `month_seen` is never newer than what is shown.
pub struct MonthSalaryUseCase {
    repositories: Repositories,
    launch: RegisterScheduledSalaryUseCase,
    launches: Option<Arc<dyn SalaryLaunchDirectory>>,
    key: Option<PreviewKey>,
}

impl MonthSalaryUseCase {
    /// Without `launches` no salary still to come is promised.
    pub fn new(
        repositories: Repositories,
        ports: Ports,
        launches: Option<Arc<dyn SalaryLaunchDirectory>>,
    ) -> Self {
        Self {
            launch: RegisterScheduledSalaryUseCase::new(repositories.clone(), ports),
            repositories,
            launches,
            key: None,
        }
    }

    pub fn sealing(mut self, key: Option<PreviewKey>) -> Self {
        self.key = key;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: MonthSalaryRequest,
    ) -> Result<MonthSalary, UseCaseError> {
        require_on_screen(actor, "employee_payment:create", ON_SCREEN)?;
        let month = request
            .reference_month
            .as_deref()
            .filter(|month| !month.is_empty())
            .ok_or_else(|| invalid("reference_month", "Informe o mês de referência."))?;
        let month = parse_month("reference_month", month)?;
        let company_id = actor.company_id();
        let registered = self
            .repositories
            .employee_payments
            .registered_salary_month(company_id, request.employee_id, month)
            .await?;
        let month_seen = self.key.as_ref().map(|key| {
            key.seal_month(&SalaryMonthGuard::new(
                company_id,
                request.employee_id,
                month,
                &registered,
            ))
        });
        let salary = match &self.launches {
            Some(launches) => {
                launches
                    .salary_to_launch(company_id, request.employee_id, month)
                    .await?
            }
            None => None,
        };
        let left = match salary {
            Some(salary) => {
                let draft = EmployeePaymentDraft {
                    company_id,
                    employee_id: request.employee_id,
                    kind: EmployeePaymentKind::Salary,
                    reference_month: month,
                    amount: salary.amount,
                    days: None,
                    due_on: salary.due_on,
                    category_id: salary.category_id,
                    notes: None,
                    origin: EmployeePaymentOrigin::ScheduledSalary(Uuid::now_v7()),
                };
                self.launch.left_to_pay(actor, draft).await?
            }
            None => None,
        };
        let advances: Vec<i64> = registered
            .iter()
            .filter(|payment| payment.kind() == EmployeePaymentKind::Advance)
            .map(EmployeePayment::amount)
            .collect();
        let sees_pay = actor.has("employee_payment:read") && !hides_pay(actor);
        Ok(MonthSalary {
            will_launch: left.is_some(),
            has_advances: !advances.is_empty(),
            left_amount: left.filter(|_| sees_pay),
            advances_amount: sees_pay.then(|| advances.iter().sum()),
            month_seen,
        })
    }
}
