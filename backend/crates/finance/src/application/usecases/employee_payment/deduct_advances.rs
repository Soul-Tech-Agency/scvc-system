use serde_json::json;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::advance_carries::AdvanceCarries;
use super::advance_carry::{carried_into, count_again};
use super::label_ids;
use super::salary_advances::{Recompute, amount_due, deducted_from, recompute, undeducted};
use super::salary_month::{ROUNDS, contention, month_changed};
use crate::application::repositories::traits::unit_of_work::{Changes, SalaryMonthGuard};
use crate::application::usecases::period_lock;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, rule};
use crate::enterprise::entities::employee_payment::EmployeePayment;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub struct DeductAdvancesRequest {
    /// The scheduled salary's payment.
    pub id: Uuid,
}

pub struct DeductAdvancesResponse {
    pub data: EmployeePayment,
    pub labels: Labels,
    pub carries: AdvanceCarries,
}

/// "Descontar" (FOL F1): takes the month's advances still not deducted off a scheduled salary
/// launched before the rule, one salary at a time and only when a member asks.
pub struct DeductAdvancesUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl DeductAdvancesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DeductAdvancesRequest,
    ) -> Result<DeductAdvancesResponse, UseCaseError> {
        actor.require("employee_payment:create")?;
        actor.require("employee_payment:read")?;

        for _ in 0..ROUNDS {
            match self.attempt(actor, request.id).await {
                Err(error) if month_changed(&error) => {}
                Err(error) => return Err(error),
                Ok(()) => return self.respond(actor, request.id).await,
            }
        }
        Err(contention())
    }

    async fn attempt(&self, actor: &Actor, id: Uuid) -> Result<(), UseCaseError> {
        let company_id = actor.company_id();
        let salary = self.find(actor, id).await?;
        if !salary.is_scheduled_salary() || salary.is_canceled() {
            return Err(rule(
                "not_scheduled_salary",
                "Só o salário lançado automaticamente tem o vale descontado.",
            ));
        }
        let title = self
            .repositories
            .titles
            .find_employee_payment_title_any(company_id, salary.id())
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        if title.has_settlements() {
            return Err(title.settled_refusal().into());
        }
        let month = self
            .repositories
            .employee_payments
            .registered_salary_month(company_id, salary.employee_id(), salary.reference_month())
            .await?;
        let missing = undeducted(&month);
        let mut advances = deducted_from(&month, salary.id());
        let carried = carried_into(&self.repositories, &salary).await?;
        let right =
            missing.is_empty() && amount_due(&salary, &advances)? == salary.amount() + carried;
        let cause = json!({
            "advance_ids": missing.iter().map(EmployeePayment::id).collect::<Vec<_>>(),
        });
        advances.extend(missing);
        let mut changes = Changes {
            salary_month: Some(SalaryMonthGuard::new(
                company_id,
                salary.employee_id(),
                salary.reference_month(),
                &month,
            )),
            periods: vec![PeriodTouch::month(company_id, salary.reference_month())],
            ..Changes::default()
        };
        changes.periods.extend(period_lock::due_months(&title));
        if !right {
            recompute(
                actor,
                Recompute {
                    gross: salary.gross(),
                    salary: &salary,
                    title,
                    advances,
                    added: None,
                    lines: None,
                    cause,
                },
                &mut changes,
            )?;
        }
        count_again(
            &self.repositories,
            actor,
            salary.employee_id(),
            &mut changes,
        )
        .await?;
        if changes.employee_payments.is_empty() {
            return Err(rule(
                "no_advance_to_deduct",
                "Não há vale deste mês para descontar.",
            ));
        }
        self.repositories.unit_of_work.commit(changes).await?;
        Ok(())
    }

    async fn find(&self, actor: &Actor, id: Uuid) -> Result<EmployeePayment, UseCaseError> {
        self.repositories
            .employee_payments
            .find(actor.company_id(), id)
            .await?
            .ok_or(UseCaseError::NotFound("employee_payment"))
    }

    async fn respond(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<DeductAdvancesResponse, UseCaseError> {
        let data = self.find(actor, id).await?;
        let carries = AdvanceCarries::load(
            &self.repositories,
            actor.company_id(),
            &[data.employee_id()],
        )
        .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&data)),
        )
        .await?;
        Ok(DeductAdvancesResponse {
            data,
            labels,
            carries,
        })
    }
}
