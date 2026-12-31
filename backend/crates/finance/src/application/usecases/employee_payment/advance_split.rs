use chrono::NaiveDate;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::advance_carry::{ADVANCE_CARRY_ACTIVE, count_again, saved};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Repositories, invalid};
use crate::enterprise::entities::employee_payment::{
    EmployeePayment, EmployeePaymentDraft, EmployeePaymentOrigin,
};
use crate::enterprise::value_objects::calendar::parse_month;
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;

pub struct AdvanceSplitRequest {
    pub employee_id: Uuid,
    pub reference_month: Option<String>,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceSplit {
    /// What each salary launched already would take, by month.
    pub deductions: Vec<(NaiveDate, i64)>,
    pub waiting_amount: i64,
}

pub struct AdvanceSplitResponse {
    /// `None` when an advance of that month does not go on to another one.
    pub data: Option<AdvanceSplit>,
}

/// What an advance not recorded yet would take off each salary (#183, AC-1 and AC-4). It counts as
/// `register` does and saves nothing.
pub struct AdvanceSplitUseCase {
    repositories: Repositories,
    carry_advances: bool,
}

impl AdvanceSplitUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            repositories,
            carry_advances: ADVANCE_CARRY_ACTIVE,
        }
    }

    /// As the release that turns [`ADVANCE_CARRY_ACTIVE`] on.
    #[cfg(test)]
    pub fn carrying_advances(mut self) -> Self {
        self.carry_advances = true;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AdvanceSplitRequest,
    ) -> Result<AdvanceSplitResponse, UseCaseError> {
        actor.require("employee_payment:create")?;
        actor.require("employee_payment:read")?;
        capped_money("amount", request.amount)?;
        let month = request
            .reference_month
            .as_deref()
            .filter(|month| !month.is_empty())
            .ok_or_else(|| invalid("reference_month", "Informe o mês de referência."))?;
        let month = parse_month("reference_month", month)?;
        let advance = EmployeePayment::new(EmployeePaymentDraft {
            company_id: actor.company_id(),
            employee_id: request.employee_id,
            kind: EmployeePaymentKind::Advance,
            reference_month: month,
            amount: request.amount,
            days: None,
            due_on: month,
            category_id: Uuid::nil(),
            notes: None,
            origin: EmployeePaymentOrigin::Manual,
        })?
        .going_on();
        let advance_id = advance.id();
        let first_launched = self
            .repositories
            .employee_payments
            .salary_history(actor.company_id(), advance.employee_id())
            .await?
            .first_launched;
        if !self.carry_advances || first_launched.is_none_or(|first| month < first) {
            return Ok(AdvanceSplitResponse { data: None });
        }

        let mut changes = Changes {
            employee_payments: vec![Stored::New(advance.clone())],
            ..Changes::default()
        };
        count_again(
            &self.repositories,
            actor,
            advance.employee_id(),
            &mut changes,
        )
        .await?;
        let own = saved(&changes, advance.clone())
            .deduction()
            .map(|deduction| (deduction.salary_id, deduction.amount));
        let others = changes
            .advance_carry
            .iter()
            .flat_map(|carry| &carry.parts)
            .flat_map(|(salary_id, parts)| {
                parts
                    .iter()
                    .filter(move |(id, _)| *id == advance_id)
                    .map(move |(_, amount)| (*salary_id, *amount))
            });
        let mut deductions: Vec<(NaiveDate, i64)> = own
            .into_iter()
            .chain(others)
            .filter_map(|(salary_id, amount)| {
                let salary = changes
                    .employee_payments
                    .iter()
                    .map(Stored::entity)
                    .find(|payment| payment.id() == salary_id)?;
                Some((salary.reference_month(), amount))
            })
            .collect();
        deductions.sort_unstable();
        let taken: i64 = deductions.iter().map(|(_, amount)| amount).sum();
        Ok(AdvanceSplitResponse {
            data: Some(AdvanceSplit {
                deductions,
                waiting_amount: advance.amount() - taken,
            }),
        })
    }
}
