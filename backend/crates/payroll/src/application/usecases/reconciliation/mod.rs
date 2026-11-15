use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use chrono::{Datelike, NaiveDate};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::finance_directory::{
    FinanceDirectory, FinancePayment, FinanceTitle, PaymentKind,
};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::application::usecases::PAYROLL_READ;
use crate::application::usecases::figures::Catalog;
use crate::application::usecases::net_pay::NetPayPurpose;
use crate::enterprise::entities::run::{Run, RunVersion};
use crate::enterprise::services::calendar::fifth_business_day;
use crate::enterprise::services::reconcile::{Decision, PaymentFacts, decide};
use crate::enterprise::value_objects::adjustment_key::thirteenth_first_key;
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::{ManagementCategory, RubricNature, RunType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Run,
    ThirteenthRun,
    PaidWithVacation,
}

impl Source {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::ThirteenthRun => "thirteenth_run",
            Self::PaidWithVacation => "paid_with_vacation",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    pub source: Source,
    pub competence: Competence,
    pub run_type: RunType,
    pub run_employee_id: Uuid,
    pub adjustment_key: Uuid,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciliationRow {
    pub employee_id: Uuid,
    pub partner_id: Uuid,
    pub name: Option<String>,
    pub purged: bool,
    pub run_employee_id: Uuid,
    pub purpose: NetPayPurpose,
    pub adjustment_key: Uuid,
    pub net: i64,
    pub origins: Vec<Origin>,
    pub payments: Vec<FinancePayment>,
    pub difference: i64,
    pub decision: Decision,
    pub payment_kind: PaymentKind,
    pub deadline: Option<NaiveDate>,
    pub unmatched_titles: Vec<FinanceTitle>,
}

pub struct GetReconciliationRequest {
    pub competence: NaiveDate,
    pub run_type: Option<String>,
}

pub struct GetReconciliationResponse {
    pub data: Vec<ReconciliationRow>,
}

pub struct ReconciliationUseCase {
    run_repository: Arc<dyn RunRepository>,
    rubric_repository: Arc<dyn RubricRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    finance_directory: Arc<dyn FinanceDirectory>,
}

pub(crate) fn thirteenth_lines(
    version: &RunVersion,
    catalog: &Catalog,
) -> Vec<(Uuid, Uuid, Uuid, i64)> {
    version
        .employees()
        .iter()
        .filter_map(|employee| {
            let amount: i64 = employee
                .lines()
                .iter()
                .filter(|line| {
                    line.nature() == RubricNature::Earning
                        && catalog.category(line.rubric_id())
                            == Some(ManagementCategory::Thirteenth)
                })
                .map(|line| line.amount())
                .sum();
            (amount > 0).then_some((
                employee.employee_id(),
                employee.partner_id(),
                employee.id(),
                amount,
            ))
        })
        .collect()
}

fn month(year: i32, month: u32) -> Result<Competence, UseCaseError> {
    Ok(Competence::of(year, month)?)
}

impl ReconciliationUseCase {
    pub fn new(
        run_repository: Arc<dyn RunRepository>,
        rubric_repository: Arc<dyn RubricRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        finance_directory: Arc<dyn FinanceDirectory>,
    ) -> Self {
        Self {
            run_repository,
            rubric_repository,
            partner_directory,
            finance_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetReconciliationRequest,
    ) -> Result<GetReconciliationResponse, UseCaseError> {
        actor.require(PAYROLL_READ)?;
        let company_id = actor.company_id();
        let competence = Competence::new("competence", request.competence)?;
        let run_type: RunType = request.run_type.as_deref().unwrap_or("monthly").parse()?;
        let year = competence.first_day().year();
        let catalog = Catalog::load(self.rubric_repository.as_ref(), company_id).await?;

        let mut origins: BTreeMap<(Uuid, Uuid), Vec<Origin>> = BTreeMap::new();
        let (payment_kind, payments_from, payments_to, deadline) = match run_type {
            RunType::Monthly => {
                let runs = self
                    .run_repository
                    .month_versions(company_id, competence, competence)
                    .await?;
                for (run, version) in runs
                    .iter()
                    .filter(|(run, _)| run.run_type() == RunType::Monthly)
                {
                    let thirteenth: HashMap<Uuid, i64> = thirteenth_lines(version, &catalog)
                        .into_iter()
                        .map(|(_, _, line, amount)| (line, amount))
                        .collect();
                    for employee in version.employees() {
                        origins
                            .entry((employee.employee_id(), employee.partner_id()))
                            .or_default()
                            .push(Origin {
                                source: Source::Run,
                                competence: run.competence(),
                                run_type: run.run_type(),
                                run_employee_id: employee.id(),
                                adjustment_key: employee.id(),
                                amount: employee.totals().net
                                    - thirteenth.get(&employee.id()).copied().unwrap_or(0),
                            });
                    }
                }
                let next = competence.next().unwrap_or(competence).first_day();
                (
                    PaymentKind::Salary,
                    competence,
                    competence,
                    fifth_business_day(next.year(), next.month()),
                )
            }
            RunType::ThirteenthSecond => {
                let runs = self
                    .run_repository
                    .month_versions(company_id, competence, competence)
                    .await?;
                for (run, version) in runs
                    .iter()
                    .filter(|(run, _)| run.run_type() == RunType::ThirteenthSecond)
                {
                    for employee in version.employees() {
                        origins
                            .entry((employee.employee_id(), employee.partner_id()))
                            .or_default()
                            .push(Origin {
                                source: Source::ThirteenthRun,
                                competence: run.competence(),
                                run_type: run.run_type(),
                                run_employee_id: employee.id(),
                                adjustment_key: employee.id(),
                                amount: employee.totals().net,
                            });
                    }
                }
                let december = month(year, 12)?;
                (
                    PaymentKind::ThirteenthSalary,
                    december,
                    december,
                    NaiveDate::from_ymd_opt(year, 12, 20),
                )
            }
            RunType::ThirteenthFirst | RunType::Vacation | RunType::Advance => {
                if competence.first_day().month() == 12 {
                    return Err(DomainError::Invalid {
                        field: "competence",
                        message: "A 1ª parcela do 13º é de janeiro a novembro.".to_string(),
                    }
                    .into());
                }
                let runs: Vec<(Run, RunVersion)> = self
                    .run_repository
                    .month_versions(company_id, month(year, 1)?, month(year, 11)?)
                    .await?;
                for (run, version) in &runs {
                    match run.run_type() {
                        RunType::ThirteenthFirst => {
                            for employee in version.employees() {
                                origins
                                    .entry((employee.employee_id(), employee.partner_id()))
                                    .or_default()
                                    .push(Origin {
                                        source: Source::ThirteenthRun,
                                        competence: run.competence(),
                                        run_type: run.run_type(),
                                        run_employee_id: employee.id(),
                                        adjustment_key: employee.id(),
                                        amount: employee.totals().net,
                                    });
                            }
                        }
                        RunType::Vacation | RunType::Advance | RunType::Monthly => {
                            for (employee_id, partner_id, line, amount) in
                                thirteenth_lines(version, &catalog)
                            {
                                origins.entry((employee_id, partner_id)).or_default().push(
                                    Origin {
                                        source: Source::PaidWithVacation,
                                        competence: run.competence(),
                                        run_type: run.run_type(),
                                        run_employee_id: line,
                                        adjustment_key: if run.run_type() == RunType::Monthly {
                                            thirteenth_first_key(line)
                                        } else {
                                            line
                                        },
                                        amount,
                                    },
                                );
                            }
                        }
                        RunType::ThirteenthSecond | RunType::Termination => {}
                    }
                }
                if run_type != RunType::ThirteenthFirst {
                    origins.retain(|_, found| {
                        found.iter().any(|origin| {
                            origin.source == Source::PaidWithVacation
                                && origin.competence == competence
                                && origin.run_type == run_type
                        })
                    });
                }
                let november = NaiveDate::from_ymd_opt(year, 11, 30);
                (
                    PaymentKind::ThirteenthSalary,
                    month(year, 1)?,
                    month(year, 11)?,
                    if run_type == RunType::ThirteenthFirst {
                        november
                    } else {
                        None
                    },
                )
            }
            RunType::Termination => {
                return Err(DomainError::Invalid {
                    field: "run_type",
                    message: "Folhas de rescisão não são conciliadas.".to_string(),
                }
                .into());
            }
        };

        let purpose = match run_type {
            RunType::Monthly => NetPayPurpose::Salary,
            RunType::ThirteenthSecond => NetPayPurpose::ThirteenthSecond,
            _ => NetPayPurpose::ThirteenthFirst,
        };
        let partner_ids: Vec<Uuid> = origins.keys().map(|(_, partner)| *partner).collect();
        let payments = self
            .finance_directory
            .employee_payments(
                company_id,
                &partner_ids,
                payments_from.first_day(),
                payments_to.first_day(),
            )
            .await?;
        let window_end = competence
            .next()
            .and_then(|next| next.last_day())
            .unwrap_or(competence.first_day());
        let unmatched = self
            .finance_directory
            .unlinked_payroll_titles(company_id, &partner_ids, competence.first_day(), window_end)
            .await?;
        let names: HashMap<Uuid, String> = self
            .partner_directory
            .names(company_id, &partner_ids)
            .await?;

        let data = origins
            .into_iter()
            .map(|((employee_id, partner_id), found)| {
                let net: i64 = found.iter().map(|origin| origin.amount).sum();
                let own: Vec<FinancePayment> = payments
                    .iter()
                    .filter(|payment| {
                        payment.partner_id == partner_id
                            && payment.kind == payment_kind
                            && !payment.canceled
                    })
                    .cloned()
                    .collect();
                let facts: Vec<PaymentFacts> = own
                    .iter()
                    .map(|payment| PaymentFacts {
                        amount: payment.amount,
                        paid: payment.paid,
                    })
                    .collect();
                let paid_twice = found
                    .iter()
                    .any(|origin| origin.source == Source::ThirteenthRun)
                    && found
                        .iter()
                        .any(|origin| origin.source == Source::PaidWithVacation);
                let chosen = found
                    .iter()
                    .find(|origin| origin.competence == competence && origin.run_type == run_type)
                    .or_else(|| {
                        found
                            .iter()
                            .find(|origin| origin.source == Source::ThirteenthRun)
                    })
                    .or_else(|| {
                        found
                            .iter()
                            .find(|origin| origin.run_type != RunType::Monthly)
                    })
                    .or_else(|| found.last())
                    .map_or((Uuid::nil(), Uuid::nil()), |origin| {
                        (origin.run_employee_id, origin.adjustment_key)
                    });
                let name = names.get(&partner_id).cloned();
                ReconciliationRow {
                    employee_id,
                    partner_id,
                    purged: name.is_none(),
                    name,
                    run_employee_id: chosen.0,
                    purpose,
                    adjustment_key: chosen.1,
                    difference: net - own.iter().map(|payment| payment.amount).sum::<i64>(),
                    decision: decide(net, &facts, paid_twice),
                    net,
                    origins: found,
                    payments: own,
                    payment_kind,
                    deadline,
                    unmatched_titles: unmatched
                        .iter()
                        .filter(|title| title.payee_partner_id == Some(partner_id))
                        .cloned()
                        .collect(),
                }
            })
            .collect();
        Ok(GetReconciliationResponse { data })
    }
}
