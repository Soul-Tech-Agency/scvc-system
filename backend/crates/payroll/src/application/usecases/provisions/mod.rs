use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::employee_directory::{DirectoryEmployee, EmployeeDirectory};
use crate::application::repositories::traits::provision_opening_repository::ProvisionOpeningRepository;
use crate::application::usecases::PAYROLL_READ;
use crate::application::usecases::charges::ChargeSources;
use crate::application::usecases::figures::Ledger;
use crate::enterprise::entities::provision_opening::ProvisionOpening;
use crate::enterprise::services::provisions::{
    Amounts, Opening, RunHistory, StatementRow, VersionConsumption, statement,
    statement_with_history,
};
use crate::enterprise::value_objects::competence::Competence;

pub const MAX_MONTHS: u32 = 120;

pub struct ProvisionSources {
    pub charges: ChargeSources,
    pub openings: Arc<dyn ProvisionOpeningRepository>,
    pub employees: Arc<dyn EmployeeDirectory>,
}

fn openings_from(
    all: &[ProvisionOpening],
    ledger: &Ledger,
    employee_id: Uuid,
    to: Competence,
) -> Vec<Opening> {
    all.iter()
        .filter(|opening| opening.employee_id() == employee_id && opening.as_of() <= to)
        .map(|opening| Opening {
            kind: opening.kind(),
            as_of: opening.as_of(),
            amount: opening.amount(),
            rates: ledger.rates(opening.as_of()),
        })
        .collect()
}

fn first_month(ledger: &Ledger, to: Competence) -> Competence {
    ledger
        .runs
        .iter()
        .map(|(run, _)| run.competence())
        .min()
        .unwrap_or(to)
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

/// `partner_id` and `terminated_on` come from the employee directory; an
/// employee it no longer knows (purged) has neither, and still counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProvisionBalance {
    pub employee_id: Uuid,
    pub partner_id: Option<Uuid>,
    pub terminated_on: Option<NaiveDate>,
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
        let company_id = actor.company_id();
        let ledger = self.ledger(company_id, to).await?;
        let start = to.months_before(MAX_MONTHS).unwrap_or(to);
        let histories: Vec<RunHistory> = self
            .sources
            .charges
            .runs
            .history(company_id, start, to)
            .await?
            .into_iter()
            .map(|(run, versions)| RunHistory {
                run_id: run.id(),
                competence: run.competence(),
                run_type: run.run_type(),
                rates: ledger.rates(run.competence()),
                versions: versions
                    .iter()
                    .map(|version| {
                        let (vacation, thirteenth) =
                            ledger.consumption_of(&run, version, request.employee_id);
                        VersionConsumption {
                            number: version.number(),
                            void: version.is_void(),
                            recorded_at: version.created_at(),
                            vacation,
                            thirteenth,
                        }
                    })
                    .collect(),
            })
            .collect();
        let all = self
            .sources
            .openings
            .list(company_id, Some(request.employee_id))
            .await?;
        let openings = openings_from(&all, &ledger, request.employee_id, to);
        let months = ledger
            .provision_months(Some(request.employee_id), first_month(&ledger, to), to)
            .remove(&request.employee_id)
            .unwrap_or_default();
        let rows = statement_with_history(&months, &histories, &openings);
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
        let all = self.sources.openings.list(company_id, None).await?;
        employees.extend(all.iter().map(ProvisionOpening::employee_id));
        let ids: Vec<Uuid> = employees.iter().copied().collect();
        let known: HashMap<Uuid, DirectoryEmployee> = self
            .sources
            .employees
            .find_many(company_id, &ids)
            .await?
            .into_iter()
            .map(|employee| (employee.id, employee))
            .collect();
        let mut months =
            ledger.provision_months(None, first_month(&ledger, competence), competence);
        let mut data = Vec::with_capacity(employees.len());
        for employee_id in employees {
            let rows = statement(
                &months.remove(&employee_id).unwrap_or_default(),
                &openings_from(&all, &ledger, employee_id, competence),
            );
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
            let employee = known.get(&employee_id);
            data.push(ProvisionBalance {
                employee_id,
                partner_id: employee.map(|employee| employee.partner_id),
                terminated_on: employee.and_then(|employee| employee.terminated_on),
                month,
                balance: last.balance,
            });
        }
        Ok(ListProvisionsResponse { data })
    }
}
