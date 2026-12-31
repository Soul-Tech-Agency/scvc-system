use std::collections::HashMap;

use serde_json::json;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::advance_carries::AdvanceCarries;
use super::advance_carry::{carried_into, count_again};
use super::label_ids;
use super::salary_advances::{Recompute, amount_due, deducted_from, recompute};
use super::salary_month::{ROUNDS, contention, month_changed};
use crate::application::repositories::traits::unit_of_work::{Changes, SalaryMonthGuard};
use crate::application::usecases::period_lock;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, rule};
use crate::enterprise::entities::employee_payment::EmployeePayment;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::salary_line::{SalaryLine, SalaryLineKind};

pub struct SalaryLineRequest {
    pub name: String,
    /// `add` or `deduct`.
    pub kind: String,
    /// Cents, always typed.
    pub amount: i64,
    pub notes: Option<String>,
}

pub struct SetSalaryLinesRequest {
    /// The scheduled salary's payment.
    pub id: Uuid,
    /// The payment's version the lines were typed over.
    pub version: i64,
    /// Every line typed for the month: they take the place of the ones typed before. The
    /// repeating ones stay.
    pub lines: Vec<SalaryLineRequest>,
}

pub struct SetSalaryLinesResponse {
    pub data: EmployeePayment,
    pub labels: Labels,
    pub undeducted_advances: HashMap<Uuid, i64>,
    pub carries: AdvanceCarries,
}

/// What adds to and what is taken off one month's automatic salary (FOL F3, FOL-23).
pub struct SetSalaryLinesUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl SetSalaryLinesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetSalaryLinesRequest,
    ) -> Result<SetSalaryLinesResponse, UseCaseError> {
        actor.require("employee_payment:create")?;
        actor.require("employee_payment:read")?;

        let lines = request
            .lines
            .iter()
            .map(|line| {
                SalaryLine::new(
                    &line.name,
                    SalaryLineKind::parse(&line.kind)?,
                    line.amount,
                    line.notes.as_deref(),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        for _ in 0..ROUNDS {
            match self.attempt(actor, &request, &lines).await {
                Err(error) if month_changed(&error) => {}
                Err(error) => return Err(error),
                Ok(()) => return self.respond(actor, request.id).await,
            }
        }
        Err(contention())
    }

    async fn attempt(
        &self,
        actor: &Actor,
        request: &SetSalaryLinesRequest,
        lines: &[SalaryLine],
    ) -> Result<(), UseCaseError> {
        let company_id = actor.company_id();
        let salary = self.find(actor, request.id).await?;
        if !salary.is_scheduled_salary() || salary.is_canceled() {
            return Err(rule(
                "not_scheduled_salary",
                "Só o salário lançado automaticamente tem acréscimos e descontos.",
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
        if salary.version() != request.version {
            return Err(RepositoryError::Conflict("finance.employee_payments".to_string()).into());
        }
        let month = self
            .repositories
            .employee_payments
            .registered_salary_month(company_id, salary.employee_id(), salary.reference_month())
            .await?;
        let lines: Vec<SalaryLine> = lines
            .iter()
            .chain(salary.lines().iter().filter(|line| line.is_repeating()))
            .cloned()
            .collect();
        let advances = deducted_from(&month, salary.id());
        let carried = carried_into(&self.repositories, &salary).await?;
        let right =
            salary.lines() == lines && amount_due(&salary, &advances)? == salary.amount() + carried;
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
                    lines: Some(lines),
                    cause: json!({}),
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
            return Ok(());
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
    ) -> Result<SetSalaryLinesResponse, UseCaseError> {
        let data = self.find(actor, id).await?;
        let carries = AdvanceCarries::load(
            &self.repositories,
            actor.company_id(),
            &[data.employee_id()],
        )
        .await?;
        let undeducted_advances = carries
            .undeducted(
                &self.repositories,
                actor.company_id(),
                std::slice::from_ref(&data),
            )
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&data)),
        )
        .await?;
        Ok(SetSalaryLinesResponse {
            data,
            labels,
            undeducted_advances,
            carries,
        })
    }
}
