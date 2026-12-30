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
use crate::enterprise::value_objects::salary_stops::SalaryStops;

/// The codes finance refuses a launch with (ADR 0015, Decision 10; Erratum 2 E2-1: a
/// payment that already exists, canceled or not, is answered `Registered`, never refused), and
/// `waiting_cancellation`, the ledger's own; `other_record_salary` comes from both.
#[cfg(test)]
pub const REJECTION_CODES: &[&str] = &[
    "partner_not_employee",
    "not_found",
    "category_kind_mismatch",
    "invalid",
    "period_closed",
    "salary_deductions_exceed",
    "another_salary_paid",
    "waiting_cancellation",
    "other_record_salary",
];

/// The message the page shows for a launch finance refused (design 1.3).
pub fn failure_message(code: &str) -> &'static str {
    match code {
        "partner_not_employee" => {
            "Esta pessoa não está marcada como Funcionário no cadastro de parceiros. Marque-a para lançar o salário."
        }
        "not_found" => {
            "A categoria do salário ou a pessoa foi removida. Escolha outra categoria no cadastro do funcionário."
        }
        "category_kind_mismatch" => {
            "A categoria do salário não é de despesa. Escolha outra no cadastro do funcionário."
        }
        "invalid" => {
            "O financeiro recusou o valor ou a data do salário. Confira o salário no cadastro do funcionário."
        }
        "period_closed" => {
            "O mês deste salário está fechado no financeiro. Depois que o dono reabrir o mês, ele é lançado na próxima rotina diária."
        }
        "another_salary_paid" => {
            "Outro salário desta pessoa neste mês já tem pagamento, então este não foi lançado para não pagar duas vezes. Se a pessoa foi recontratada neste mês, o salário deste cadastro precisa ser registrado à mão, em Financeiro, Pagamentos a funcionários."
        }
        "waiting_cancellation" => {
            "Este mês ainda não foi lançado: ele espera o financeiro cancelar o salário do cadastro anterior desta pessoa e entra sozinho depois disso. Se o mês estiver fechado no financeiro, o dono precisa reabrir."
        }
        "other_record_salary" => {
            "O salário de outro cadastro desta pessoa neste mês já está no financeiro, em aberto ou pago, então este não foi lançado. Se falta pagar o valor deste cadastro, registre à mão em Financeiro, Pagamentos a funcionários, depois de pagar o outro: registrar antes cancela o que está em aberto."
        }
        "salary_deductions_exceed" => {
            "Os descontos de todo mês deste funcionário passam do salário deste mês. Ajuste-os; o salário é lançado de novo na próxima rotina diária."
        }
        _ => "Não foi possível lançar este mês. Ele é lançado de novo na próxima rotina diária.",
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
    pub stops: SalaryStops,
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
        let stops = self.ledger.stops(actor.company_id(), employee.id()).await?;
        Ok(ListSalaryLaunchesResponse {
            stops,
            meta: PageMeta::new(&page, found.total),
            data: found.items,
            payments,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_refusal_code_of_finance_has_its_own_message() {
        let messages: std::collections::BTreeSet<&str> = REJECTION_CODES
            .iter()
            .map(|code| failure_message(code))
            .collect();

        assert_eq!(messages.len(), REJECTION_CODES.len());
        assert!(!messages.contains(failure_message("unknown")));
        assert!(failure_message("category_kind_mismatch").contains("despesa"));
    }
}
