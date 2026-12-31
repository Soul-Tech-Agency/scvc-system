use chrono::NaiveDate;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::advance_carry::count_again;
use super::salary_advances::{Recompute, deducted_from, open_title, recompute};
use super::salary_month::{ROUNDS, contention, month_changed};
use crate::application::repositories::traits::unit_of_work::{
    Changes, RepeatingLinesChange, RepeatingLinesGuard,
};
use crate::application::usecases::{Ports, Repositories, rule};
use crate::enterprise::entities::employee_payment::EmployeePayment;
use crate::enterprise::entities::repeating_salary_lines::{
    RepeatingLine, RepeatingPeriod, RepeatingSalaryLines, RepeatingValue,
};
use crate::enterprise::value_objects::calendar::{format_month, parse_month};
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::salary_line::{SalaryLine, SalaryLineKind};
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;

pub struct GetRepeatingLinesRequest {
    pub employee_id: Uuid,
}

pub struct RepeatingLinesResponse {
    pub data: RepeatingSalaryLines,
}

/// What repeats every month on an employee's automatic salary; nobody set is an empty list.
pub struct GetRepeatingLinesUseCase {
    repositories: Repositories,
}

impl GetRepeatingLinesUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetRepeatingLinesRequest,
    ) -> Result<RepeatingLinesResponse, UseCaseError> {
        actor.require("employee_payment:read")?;
        let data = self
            .repositories
            .employee_payments
            .repeating_salary_lines(actor.company_id(), request.employee_id)
            .await?
            .unwrap_or_else(|| RepeatingSalaryLines::new(actor.company_id(), request.employee_id));
        Ok(RepeatingLinesResponse { data })
    }
}

pub struct RepeatingLineRequest {
    pub name: String,
    /// `add` or `deduct`.
    pub kind: String,
    /// Cents; the line has it or `rate`.
    pub amount: Option<i64>,
    /// A percentage of the gross, always typed: `7.5`.
    pub rate: Option<String>,
    pub notes: Option<String>,
    /// `yyyy-mm`; without it the line never ends.
    pub last_month: Option<String>,
}

impl RepeatingLineRequest {
    fn line(&self) -> Result<RepeatingLine, DomainError> {
        let value = match (self.amount, self.rate.as_deref()) {
            (Some(amount), None) => RepeatingValue::Amount(amount),
            (None, Some(rate)) => RepeatingValue::Rate(WithholdingRate::parse(rate)?),
            _ => {
                return Err(DomainError::Invalid {
                    field: "amount",
                    message: "Informe um valor ou um percentual do salário bruto.".to_string(),
                });
            }
        };
        Ok(RepeatingLine {
            name: self.name.trim().to_string(),
            kind: SalaryLineKind::parse(&self.kind)?,
            value,
            notes: self
                .notes
                .as_deref()
                .map(str::trim)
                .filter(|notes| !notes.is_empty())
                .map(str::to_string),
            last_month: self
                .last_month
                .as_deref()
                .map(|month| parse_month("last_month", month))
                .transpose()?,
        })
    }
}

pub struct SetRepeatingLinesRequest {
    pub employee_id: Uuid,
    /// The version the lines were typed over; 0 when the employee had none.
    pub version: i64,
    /// `yyyy-mm`: the lines hold from this month on, in the place of everything set for it and
    /// later.
    pub first_month: String,
    pub lines: Vec<RepeatingLineRequest>,
}

/// Saves what repeats every month (FOL F5, FOL-34) and applies it to the automatic salaries
/// launched already from that month on. A salary with any settlement never changes, and a closed
/// month refuses the whole save: `first_month`, or one whose salary would change.
pub struct SetRepeatingLinesUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl SetRepeatingLinesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetRepeatingLinesRequest,
    ) -> Result<RepeatingLinesResponse, UseCaseError> {
        actor.require("employee_payment:create")?;
        actor.require("employee_payment:read")?;

        let first_month = parse_month("first_month", &request.first_month)?;
        let lines = request
            .lines
            .iter()
            .map(RepeatingLineRequest::line)
            .collect::<Result<Vec<_>, _>>()?;
        let types = self
            .ports
            .partners
            .types(actor.company_id(), &[request.employee_id])
            .await?;
        if !types
            .get(&request.employee_id)
            .ok_or(UseCaseError::NotFound("partner"))?
            .contains(&PartnerType::Employee)
        {
            return Err(rule(
                "partner_not_employee",
                "Esta pessoa não está cadastrada como funcionário.",
            ));
        }
        for _ in 0..ROUNDS {
            match self.attempt(actor, &request, first_month, &lines).await {
                Err(error) if month_changed(&error) => {}
                Err(error) => return Err(error),
                Ok(()) => {
                    return GetRepeatingLinesUseCase::new(self.repositories.clone())
                        .handle(
                            actor,
                            GetRepeatingLinesRequest {
                                employee_id: request.employee_id,
                            },
                        )
                        .await;
                }
            }
        }
        Err(contention())
    }

    async fn attempt(
        &self,
        actor: &Actor,
        request: &SetRepeatingLinesRequest,
        first_month: NaiveDate,
        lines: &[RepeatingLine],
    ) -> Result<(), UseCaseError> {
        let (company_id, employee_id) = (actor.company_id(), request.employee_id);
        let payments = &self.repositories.employee_payments;
        let stored = payments
            .repeating_salary_lines(company_id, employee_id)
            .await?;
        let version = stored.as_ref().map(RepeatingSalaryLines::version);
        if version.unwrap_or_default() != request.version {
            return Err(contention());
        }
        let before = stored.unwrap_or_else(|| RepeatingSalaryLines::new(company_id, employee_id));
        let mut after = before.clone();
        after.change_from(first_month, lines.to_vec())?;

        let months = payments
            .registered_salary_months_from(company_id, employee_id, first_month)
            .await?;
        let salaries: Vec<&EmployeePayment> = months
            .iter()
            .filter(|payment| payment.is_scheduled_salary())
            .collect();
        let mut changes = Changes::audited(
            ActionPerformed::new(
                actor,
                "finance.employee_payment.repeating_lines_change",
                "employee",
                employee_id,
            )
            .before(json!({ "periods": periods_json(before.periods()) }))
            .after(json!({ "periods": periods_json(after.periods()) }))
            .personal_fields(["/periods"])
            .read_permission("employee_payment:read")
            .subject_ids([employee_id]),
        );
        changes
            .periods
            .push(PeriodTouch::month(company_id, first_month));
        for salary in &salaries {
            let month = salary.reference_month();
            let lines: Vec<SalaryLine> = salary
                .lines()
                .iter()
                .filter(|line| !line.is_repeating())
                .cloned()
                .chain(after.lines_of(month, salary.gross())?)
                .collect();
            if salary.lines() == lines {
                continue;
            }
            let Some(title) = open_title(&self.repositories, salary).await? else {
                continue;
            };
            recompute(
                actor,
                Recompute {
                    gross: salary.gross(),
                    salary,
                    title,
                    advances: deducted_from(&months, salary.id()),
                    added: None,
                    lines: Some(lines),
                    cause: json!({}),
                },
                &mut changes,
            )
            .map_err(|error| in_month(error, month))?;
            changes.periods.push(PeriodTouch::month(company_id, month));
        }
        count_again(&self.repositories, actor, employee_id, &mut changes).await?;
        let mut launched: Vec<Uuid> = salaries.iter().map(|salary| salary.id()).collect();
        launched.sort();
        changes.repeating_lines = Some(RepeatingLinesGuard {
            company_id,
            employee_id,
            version,
            change: Some(RepeatingLinesChange {
                lines: after,
                first_month,
                launched,
            }),
        });
        self.repositories.unit_of_work.commit(changes).await?;
        Ok(())
    }
}

/// Says which month refused the lines.
fn in_month(error: UseCaseError, month: NaiveDate) -> UseCaseError {
    match error {
        UseCaseError::Domain(DomainError::Rule { code, message }) => {
            rule(code, &format!("Em {}: {message}", format_month(month)))
        }
        other => other,
    }
}

fn periods_json(periods: &[RepeatingPeriod]) -> Value {
    periods
        .iter()
        .map(|period| {
            let lines: Value = period
                .lines
                .iter()
                .map(|line| {
                    let (amount, rate) = match line.value {
                        RepeatingValue::Amount(amount) => (Some(amount), None),
                        RepeatingValue::Rate(rate) => (None, Some(rate.as_decimal())),
                    };
                    json!({
                        "name": line.name,
                        "kind": line.kind.as_str(),
                        "amount": amount,
                        "rate": rate,
                        "notes": line.notes,
                        "last_month": line.last_month,
                    })
                })
                .collect();
            json!({ "first_month": period.first_month, "lines": lines })
        })
        .collect()
}
