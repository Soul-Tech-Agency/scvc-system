use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::advance_carry::{ADVANCE_CARRY_ACTIVE, count_again, saved};
use crate::application::ports::salary_launch_directory::SalaryLaunchDirectory;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::period_lock::{closed_months, due_months};
use crate::application::usecases::{Repositories, invalid};
use crate::enterprise::entities::employee_payment::{
    EmployeePayment, EmployeePaymentDraft, EmployeePaymentOrigin,
};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::parse_month;
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct AdvanceSplitRequest {
    pub employee_id: Uuid,
    pub reference_month: Option<String>,
    pub amount: i64,
}

/// Why the salary of the advance's own month takes nothing of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoDeduction {
    SalaryPaid,
    /// Its own month or the due one.
    MonthClosed,
    SalaryNotLaunched,
    /// The employee has no automatic salary yet, and the first one will be of its month.
    FirstSalaryNotLaunched,
    /// The other advances and discounts took all it could give.
    SalaryUsedUp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceSplit {
    /// What each salary launched already would take, by month.
    pub deductions: Vec<(NaiveDate, i64)>,
    pub waiting_amount: i64,
    /// `None` when the salary of its own month takes a part, or that salary isn't there and a later
    /// one takes it.
    pub no_deduction: Option<NoDeduction>,
}

pub struct AdvanceSplitResponse {
    /// `None` when an advance of that month does not go on to another one, or no automatic salary was
    /// launched for the employee and none of that month will be.
    pub data: Option<AdvanceSplit>,
}

/// What an advance not recorded yet would take off each salary (#183, AC-1 and AC-4). It counts as
/// `register` does and saves nothing.
pub struct AdvanceSplitUseCase {
    repositories: Repositories,
    launches: Option<Arc<dyn SalaryLaunchDirectory>>,
    carry_advances: bool,
}

impl AdvanceSplitUseCase {
    /// Without `launches` no salary still to come is promised.
    pub fn new(
        repositories: Repositories,
        launches: Option<Arc<dyn SalaryLaunchDirectory>>,
    ) -> Self {
        Self {
            repositories,
            launches,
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
        let history = self
            .repositories
            .employee_payments
            .salary_history(actor.company_id(), advance.employee_id())
            .await?;
        if !self.carry_advances || history.first_launched.is_some_and(|first| month < first) {
            return Ok(AdvanceSplitResponse { data: None });
        }
        let typed = history.registered.iter().any(|payment| {
            payment.kind() == EmployeePaymentKind::Salary && payment.reference_month() == month
        });
        if history.first_launched.is_none() && (typed || !self.will_launch(&advance).await?) {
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
        let no_deduction = if deductions.iter().any(|(taken_in, _)| *taken_in == month) {
            None
        } else if history.first_launched.is_none() {
            Some(NoDeduction::FirstSalaryNotLaunched)
        } else {
            let salary = history.registered.iter().find(|payment| {
                payment.is_scheduled_salary() && payment.reference_month() == month
            });
            if salary.is_none() && !deductions.is_empty() {
                None
            } else {
                Some(self.why_nothing(salary).await?)
            }
        };
        Ok(AdvanceSplitResponse {
            data: Some(AdvanceSplit {
                deductions,
                waiting_amount: advance.amount() - taken,
                no_deduction,
            }),
        })
    }

    async fn will_launch(&self, advance: &EmployeePayment) -> Result<bool, UseCaseError> {
        let Some(launches) = &self.launches else {
            return Ok(false);
        };
        launches
            .will_launch(
                advance.company_id(),
                advance.employee_id(),
                advance.reference_month(),
            )
            .await
    }

    async fn why_nothing(
        &self,
        salary: Option<&EmployeePayment>,
    ) -> Result<NoDeduction, UseCaseError> {
        let Some(salary) = salary else {
            return Ok(NoDeduction::SalaryNotLaunched);
        };
        let origin = TitleOrigin::EmployeePayment(salary.id());
        let titles = self
            .repositories
            .titles
            .by_origins(salary.company_id(), &[origin])
            .await?;
        if titles.iter().any(Title::has_settlements) {
            return Ok(NoDeduction::SalaryPaid);
        }
        let mut months = vec![salary.reference_month()];
        months.extend(titles.iter().flat_map(due_months).map(|touch| touch.month));
        let closed = closed_months(&self.repositories, salary.company_id(), &months).await?;
        Ok(if closed.is_empty() {
            NoDeduction::SalaryUsedUp
        } else {
            NoDeduction::MonthClosed
        })
    }
}
