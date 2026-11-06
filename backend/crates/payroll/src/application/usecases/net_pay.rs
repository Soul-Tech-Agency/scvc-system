use std::sync::Arc;

use chrono::{Datelike, NaiveDate};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::application::usecases::PAYROLL_READ;
use crate::application::usecases::figures::Catalog;
use crate::application::usecases::reconciliation::thirteenth_lines;
use crate::enterprise::entities::run::current;
use crate::enterprise::services::calendar::fifth_business_day;
use crate::enterprise::value_objects::adjustment_key::thirteenth_first_key;
use crate::enterprise::value_objects::kinds::RunType;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NetPayPurpose {
    Salary,
    ThirteenthFirst,
    ThirteenthSecond,
}

impl NetPayPurpose {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Salary => "salary",
            Self::ThirteenthFirst => "thirteenth_first",
            Self::ThirteenthSecond => "thirteenth_second",
        }
    }

    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "salary" => Ok(Self::Salary),
            "thirteenth_first" => Ok(Self::ThirteenthFirst),
            "thirteenth_second" => Ok(Self::ThirteenthSecond),
            _ => Err(DomainError::Invalid {
                field: "purpose",
                message: "Finalidade inválida.".to_string(),
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetPay {
    pub purpose: NetPayPurpose,
    pub amount: i64,
    pub reference_month: NaiveDate,
    pub default_due_on: Option<NaiveDate>,
    pub current: bool,
    pub origin_id: Uuid,
}

pub struct NetPayQuery {
    run_repository: Arc<dyn RunRepository>,
    rubric_repository: Arc<dyn RubricRepository>,
}

fn invalid(message: &str) -> UseCaseError {
    DomainError::Invalid {
        field: "payroll_run_employee_id",
        message: message.to_string(),
    }
    .into()
}

impl NetPayQuery {
    pub fn new(
        run_repository: Arc<dyn RunRepository>,
        rubric_repository: Arc<dyn RubricRepository>,
    ) -> Self {
        Self {
            run_repository,
            rubric_repository,
        }
    }

    pub async fn net_pay(
        &self,
        actor: &Actor,
        partner_id: Uuid,
        run_employee_id: Uuid,
        purpose: NetPayPurpose,
    ) -> Result<NetPay, UseCaseError> {
        actor.require(PAYROLL_READ)?;
        let company_id = actor.company_id();
        let (run, versions) = self
            .run_repository
            .run_of_line(company_id, run_employee_id)
            .await?
            .ok_or(UseCaseError::NotFound("payroll_run_employee"))?;
        let version = versions
            .iter()
            .find(|version| {
                version
                    .employees()
                    .iter()
                    .any(|employee| employee.id() == run_employee_id)
            })
            .ok_or(UseCaseError::NotFound("payroll_run_employee"))?;
        let line = version
            .employees()
            .iter()
            .find(|employee| {
                employee.id() == run_employee_id && employee.partner_id() == partner_id
            })
            .ok_or(UseCaseError::NotFound("payroll_run_employee"))?;
        let is_current = current(&versions).is_some_and(|latest| latest.id() == version.id());
        let reference = run.competence().first_day();
        let year = reference.year();
        let catalog = Catalog::load(self.rubric_repository.as_ref(), company_id).await?;
        let thirteenth: i64 = thirteenth_lines(version, &catalog)
            .into_iter()
            .find(|(_, _, id, _)| *id == run_employee_id)
            .map_or(0, |(_, _, _, amount)| amount);
        let no_thirteenth = || invalid("Esta linha não tem 13º.");
        let (amount, default_due_on, origin_id) = match (run.run_type(), purpose) {
            (RunType::Monthly, NetPayPurpose::Salary) => {
                let next = run
                    .competence()
                    .next()
                    .unwrap_or(run.competence())
                    .first_day();
                (
                    line.totals().net - thirteenth,
                    fifth_business_day(next.year(), next.month()),
                    run_employee_id,
                )
            }
            (RunType::Monthly, NetPayPurpose::ThirteenthFirst) if thirteenth > 0 => {
                let next = run
                    .competence()
                    .next()
                    .unwrap_or(run.competence())
                    .first_day();
                (
                    thirteenth,
                    fifth_business_day(next.year(), next.month()),
                    thirteenth_first_key(run_employee_id),
                )
            }
            (RunType::ThirteenthFirst, NetPayPurpose::ThirteenthFirst) => (
                line.totals().net,
                NaiveDate::from_ymd_opt(year, 11, 30),
                run_employee_id,
            ),
            (RunType::ThirteenthSecond, NetPayPurpose::ThirteenthSecond) => (
                line.totals().net,
                NaiveDate::from_ymd_opt(year, 12, 20),
                run_employee_id,
            ),
            (RunType::Vacation | RunType::Advance, NetPayPurpose::ThirteenthFirst) => {
                if thirteenth == 0 {
                    return Err(invalid("Esta folha de férias não tem 13º."));
                }
                (thirteenth, None, run_employee_id)
            }
            (RunType::Termination, _) => {
                return Err(invalid("Folhas de rescisão não são conciliadas."));
            }
            _ => return Err(no_thirteenth()),
        };
        Ok(NetPay {
            purpose,
            amount,
            reference_month: reference,
            default_due_on,
            current: is_current,
            origin_id,
        })
    }
}
