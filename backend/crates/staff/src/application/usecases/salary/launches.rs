use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::access;
use crate::application::ports::finance_directory::{DirectorySalaryPayment, FinanceDirectory};
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::salary_ledger_repository::SalaryLedgerRepository;
use crate::application::usecases::{require_or_hide, today};
use crate::enterprise::entities::salary_launch::SalaryLaunch;

/// The message the page shows for a launch finance refused (design 1.3).
pub fn failure_message(code: &str) -> &'static str {
    match code {
        "not_found" => {
            "A categoria do salário ou a pessoa foi removida. Confira o cadastro do funcionário."
        }
        "category_kind_mismatch" => {
            "A categoria do salário não é de despesa. Escolha outra no cadastro do funcionário."
        }
        "partner_not_employee" => "Marque esta pessoa como Funcionário no cadastro de parceiros.",
        _ => "O financeiro recusou o lançamento. Confira o salário no cadastro do funcionário.",
    }
}

pub struct ListSalaryLaunchesRequest {
    pub employee_id: Uuid,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListSalaryLaunchesResponse {
    pub data: Vec<SalaryLaunch>,
    pub payments: HashMap<Uuid, DirectorySalaryPayment>,
    pub meta: PageMeta,
}

/// `GET /employees/{id}/salary-launches`: the employee's launched months, newest first,
/// with what finance holds for each (one port call per page).
pub struct ListSalaryLaunchesUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    ledger: Arc<dyn SalaryLedgerRepository>,
    finance: Arc<dyn FinanceDirectory>,
}

impl ListSalaryLaunchesUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        ledger: Arc<dyn SalaryLedgerRepository>,
        finance: Arc<dyn FinanceDirectory>,
    ) -> Self {
        Self {
            employee_repository,
            ledger,
            finance,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListSalaryLaunchesRequest,
    ) -> Result<ListSalaryLaunchesResponse, UseCaseError> {
        require_or_hide(
            actor,
            "employee:read",
            self.employee_repository.as_ref(),
            today(),
        )
        .await?;
        access::require_read(actor)?;

        let page = PageRequest::new(request.page, request.per_page)?;
        let employee = self
            .employee_repository
            .find_by_id(actor.company_id(), request.employee_id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        let found = self
            .ledger
            .launches(actor.company_id(), employee.id(), &page)
            .await?;
        let launch_ids: Vec<Uuid> = found
            .items
            .iter()
            .filter(|launch| launch.employee_payment_id().is_some())
            .map(SalaryLaunch::id)
            .collect();
        let payments = if launch_ids.is_empty() {
            HashMap::new()
        } else {
            self.finance
                .salary_payments(actor.company_id(), &launch_ids)
                .await?
        };
        Ok(ListSalaryLaunchesResponse {
            meta: PageMeta::new(&page, found.total),
            data: found.items,
            payments,
        })
    }
}
