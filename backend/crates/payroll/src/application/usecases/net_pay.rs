use std::sync::Arc;

use chrono::{Datelike, NaiveDate};
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::application::usecases::figures::Catalog;
use crate::application::usecases::reconciliation::thirteenth_lines;
use crate::enterprise::entities::run::current;
use crate::enterprise::services::calendar::fifth_business_day;
use crate::enterprise::value_objects::kinds::RunType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetPay {
    pub purpose: NetPayPurpose,
    pub amount: i64,
    pub reference_month: NaiveDate,
    pub default_due_on: Option<NaiveDate>,
    pub current: bool,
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
        company_id: Uuid,
        partner_id: Uuid,
        run_employee_id: Uuid,
    ) -> Result<NetPay, UseCaseError> {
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
        let (purpose, amount, default_due_on) = match run.run_type() {
            RunType::Monthly => {
                let next = run
                    .competence()
                    .next()
                    .unwrap_or(run.competence())
                    .first_day();
                (
                    NetPayPurpose::Salary,
                    line.totals().net,
                    fifth_business_day(next.year(), next.month()),
                )
            }
            RunType::ThirteenthFirst => (
                NetPayPurpose::ThirteenthFirst,
                line.totals().net,
                NaiveDate::from_ymd_opt(year, 11, 30),
            ),
            RunType::ThirteenthSecond => (
                NetPayPurpose::ThirteenthSecond,
                line.totals().net,
                NaiveDate::from_ymd_opt(year, 12, 20),
            ),
            RunType::Vacation | RunType::Advance => {
                let catalog = Catalog::load(self.rubric_repository.as_ref(), company_id).await?;
                let amount = thirteenth_lines(version, &catalog)
                    .into_iter()
                    .find(|(_, _, id, _)| *id == run_employee_id)
                    .map(|(_, _, _, amount)| amount)
                    .ok_or_else(|| invalid("Esta folha de férias não tem 13º."))?;
                (NetPayPurpose::ThirteenthFirst, amount, None)
            }
            RunType::Termination => return Err(invalid("Folhas de rescisão não são conciliadas.")),
        };
        Ok(NetPay {
            purpose,
            amount,
            reference_month: reference,
            default_due_on,
            current: is_current,
        })
    }
}
