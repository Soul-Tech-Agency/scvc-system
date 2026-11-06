use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::provision_opening_repository::ProvisionOpeningRepository;
use crate::application::usecases::PAYROLL_READ;
use crate::application::usecases::charges::ChargeSources;
use crate::application::usecases::figures::Ledger;
use crate::enterprise::services::provisions::{Amounts, Opening, StatementRow, statement};
use crate::enterprise::value_objects::competence::Competence;

pub const MAX_MONTHS: u32 = 120;

pub struct ProvisionSources {
    pub charges: ChargeSources,
    pub openings: Arc<dyn ProvisionOpeningRepository>,
}

async fn employee_statement(
    sources: &ProvisionSources,
    ledger: &Ledger,
    company_id: Uuid,
    employee_id: Uuid,
    to: Competence,
) -> Result<Vec<StatementRow>, UseCaseError> {
    let openings: Vec<Opening> = sources
        .openings
        .list(company_id, Some(employee_id))
        .await?
        .into_iter()
        .filter(|opening| opening.as_of() <= to)
        .map(|opening| Opening {
            kind: opening.kind(),
            as_of: opening.as_of(),
            amount: opening.amount(),
            rates: ledger.rates(opening.as_of()),
        })
        .collect();
    let start = ledger
        .runs
        .iter()
        .map(|(run, _)| run.competence())
        .min()
        .unwrap_or(to);
    Ok(statement(
        &ledger.provision_months(employee_id, start, to),
        &openings,
    ))
}

fn invalid_range() -> UseCaseError {
    DomainError::Invalid {
        field: "to",
        message: "O período vai de um mês até no máximo 10 anos depois.".to_string(),
    }
    .into()
}

pub struct GetProvisionStatementRequest {
    pub employee_id: Uuid,
    pub from: NaiveDate,
    pub to: NaiveDate,
}

pub struct GetProvisionStatementResponse {
    pub data: Vec<StatementRow>,
}

pub struct ListProvisionsRequest {
    pub competence: NaiveDate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProvisionBalance {
    pub employee_id: Uuid,
    pub month: Amounts,
    pub balance: Amounts,
}

pub struct ListProvisionsResponse {
    pub data: Vec<ProvisionBalance>,
}

pub struct ProvisionsUseCase {
    sources: ProvisionSources,
}

impl ProvisionsUseCase {
    pub fn new(sources: ProvisionSources) -> Self {
        Self { sources }
    }

    async fn ledger(&self, company_id: Uuid, to: Competence) -> Result<Ledger, UseCaseError> {
        let from = to.months_before(MAX_MONTHS).unwrap_or(to);
        Ledger::load(&self.sources.charges.ledger(), company_id, from, to).await
    }

    pub async fn statement(
        &self,
        actor: &Actor,
        request: GetProvisionStatementRequest,
    ) -> Result<GetProvisionStatementResponse, UseCaseError> {
        actor.require(PAYROLL_READ)?;
        let from = Competence::new("from", request.from)?;
        let to = Competence::new("to", request.to)?;
        if from > to
            || to
                .months_before(MAX_MONTHS)
                .is_some_and(|limit| from < limit)
        {
            return Err(invalid_range());
        }
        let ledger = self.ledger(actor.company_id(), to).await?;
        let rows = employee_statement(
            &self.sources,
            &ledger,
            actor.company_id(),
            request.employee_id,
            to,
        )
        .await?;
        Ok(GetProvisionStatementResponse {
            data: rows
                .into_iter()
                .filter(|row| row.competence >= from)
                .collect(),
        })
    }

    pub async fn list(
        &self,
        actor: &Actor,
        request: ListProvisionsRequest,
    ) -> Result<ListProvisionsResponse, UseCaseError> {
        actor.require(PAYROLL_READ)?;
        let company_id = actor.company_id();
        let competence = Competence::new("competence", request.competence)?;
        let ledger = self.ledger(company_id, competence).await?;
        let mut employees: BTreeSet<Uuid> = ledger
            .runs
            .iter()
            .flat_map(|(_, version)| {
                version
                    .employees()
                    .iter()
                    .map(|employee| employee.employee_id())
            })
            .collect();
        employees.extend(
            self.sources
                .openings
                .list(company_id, None)
                .await?
                .iter()
                .map(|opening| opening.employee_id()),
        );
        let mut data = Vec::with_capacity(employees.len());
        for employee_id in employees {
            let rows =
                employee_statement(&self.sources, &ledger, company_id, employee_id, competence)
                    .await?;
            let Some(last) = rows.last() else {
                continue;
            };
            let month = rows.iter().filter(|row| row.competence == competence).fold(
                Amounts::default(),
                |sum, row| match row.kind {
                    crate::enterprise::services::provisions::RowKind::Consumption => Amounts {
                        vacation: sum.vacation - row.amounts.vacation,
                        vacation_charges: sum.vacation_charges - row.amounts.vacation_charges,
                        thirteenth: sum.thirteenth - row.amounts.thirteenth,
                        thirteenth_charges: sum.thirteenth_charges - row.amounts.thirteenth_charges,
                    },
                    _ => Amounts {
                        vacation: sum.vacation + row.amounts.vacation,
                        vacation_charges: sum.vacation_charges + row.amounts.vacation_charges,
                        thirteenth: sum.thirteenth + row.amounts.thirteenth,
                        thirteenth_charges: sum.thirteenth_charges + row.amounts.thirteenth_charges,
                    },
                },
            );
            data.push(ProvisionBalance {
                employee_id,
                month,
                balance: last.balance,
            });
        }
        Ok(ListProvisionsResponse { data })
    }
}
