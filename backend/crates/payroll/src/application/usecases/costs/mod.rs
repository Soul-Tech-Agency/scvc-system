use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::repositories::traits::allocation_repository::AllocationRepository;
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::usecases::allocation::{administrative, removed_by};
use crate::application::usecases::charges::ChargeSources;
use crate::application::usecases::figures::{Ledger, charges_of_month};
use crate::application::usecases::{PAYROLL_READ, PAYROLL_SUMMARY_READ, require_any};
use crate::enterprise::entities::cost_center::CostCenter;
use crate::enterprise::services::allocation::{allocate, effective};
use crate::enterprise::services::cost::{EmployeeCost, EmployeeMonth, employer_costs};
use crate::enterprise::services::provisions::accrual;
use crate::enterprise::value_objects::competence::Competence;

pub struct CostSources {
    pub charges: ChargeSources,
    pub allocations: Arc<dyn AllocationRepository>,
    pub cost_centers: Arc<dyn CostCenterRepository>,
    pub employees: Arc<dyn EmployeeDirectory>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CostRow {
    pub cost: EmployeeCost,
    pub partner_id: Uuid,
    pub pending: bool,
}

/// `people` are the persons with a cost here: a person hired twice in the month is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CenterCost {
    pub amount: i64,
    pub people: usize,
    pub pending: bool,
}

pub struct MonthCosts {
    pub competence: Competence,
    pub estimated: bool,
    pub employees: Vec<CostRow>,
    pub centers: BTreeMap<Uuid, CenterCost>,
    partners: BTreeMap<Uuid, BTreeSet<Uuid>>,
}

/// How many months `by_field` reads at most, both ends included: each one is its own round of
/// queries.
const MAX_FIELD_MONTHS: u32 = 24;

/// The employer cost of one talhão in one month, in cents. `OnePerson` is that person's pay:
/// whoever shows it, or a total or a comparison that includes it, needs `payroll:read`. It has no
/// `Debug` so that it never reaches a log.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FieldAmount {
    People(i64),
    OnePerson(i64),
}

/// The employer cost of one talhão in one month. It has no `Debug`, as `FieldAmount`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct FieldCost {
    pub field_id: Uuid,
    pub month: NaiveDate,
    pub amount: FieldAmount,
}

/// The employer cost of one sector in one month. `amount` is `None` when the whole cost is one
/// person's and the caller lacks `payroll:read`: it would be that person's pay. It has no `Debug`
/// so that it never reaches a log.
#[derive(Clone, PartialEq, Eq)]
pub struct SectorCost {
    pub cost_center: CostCenter,
    pub amount: Option<i64>,
    pub single_person: bool,
    pub pending: bool,
}

/// `total` sums only the amounts shown, so a hidden one can't be found by subtraction.
pub struct SectorCosts {
    pub competence: Competence,
    pub estimated: bool,
    pub sectors: Vec<SectorCost>,
    pub total: i64,
    pub hidden: usize,
}

pub struct GetEmployerCostsRequest {
    pub competence: NaiveDate,
}

pub struct EmployerCostsUseCase {
    sources: CostSources,
}

impl EmployerCostsUseCase {
    pub fn new(sources: CostSources) -> Self {
        Self { sources }
    }

    pub(crate) async fn month(
        &self,
        company_id: Uuid,
        competence: Competence,
    ) -> Result<MonthCosts, UseCaseError> {
        let ledger = Ledger::load(
            &self.sources.charges.ledger(),
            company_id,
            competence,
            competence,
        )
        .await?;
        let charges = charges_of_month(
            company_id,
            competence,
            &ledger,
            self.sources.charges.guides.as_ref(),
            self.sources.charges.codes.as_ref(),
            self.sources.charges.finance.as_ref(),
        )
        .await?;
        let month = ledger.month(competence);
        let fgts_total = charges
            .fgts_actual
            .unwrap_or_else(|| month.values().map(|figures| figures.fgts_amount).sum());
        let previdenciario_total = charges
            .monthly
            .actual
            .employer_previdenciario
            .unwrap_or(charges.monthly.employer_estimate());
        let thirteenth_total = charges.thirteenth.map_or(0, |group| {
            group
                .actual
                .employer_previdenciario
                .unwrap_or(group.employer_estimate())
        });
        let rates = ledger.rates(competence);
        let months = ledger.provision_months(None, competence, competence);
        let inputs: Vec<EmployeeMonth> = month
            .iter()
            .map(|(employee_id, figures)| {
                let provisions = months
                    .get(employee_id)
                    .and_then(|facts| facts.first())
                    .and_then(|facts| {
                        facts
                            .base_salary
                            .map(|base| accrual(base + facts.variable_average, rates).total())
                    })
                    .unwrap_or(0);
                EmployeeMonth {
                    employee_id: *employee_id,
                    earnings: figures.earnings,
                    consumed: figures.consumed(),
                    inss_base: figures.inss_base,
                    inss_base_thirteenth: figures.inss_base_thirteenth,
                    fgts_amount: figures.fgts_amount,
                    provisions,
                }
            })
            .collect();
        let costs = employer_costs(&inputs, fgts_total, previdenciario_total, thirteenth_total);

        let ids: Vec<Uuid> = costs.iter().map(|cost| cost.employee_id).collect();
        let allocations = self
            .sources
            .allocations
            .list(company_id, Some(&ids))
            .await?;
        let centers = self
            .sources
            .cost_centers
            .list_with_removed(company_id)
            .await?;
        let live: Vec<Uuid> = centers
            .iter()
            .filter(|center| center.deleted_at().is_none())
            .map(|center| center.id())
            .collect();
        let removed = removed_by(&centers, competence);
        let admin = administrative(&centers).unwrap_or_default();
        let fields: BTreeMap<Uuid, Option<Uuid>> = self
            .sources
            .employees
            .find_many(company_id, &ids)
            .await?
            .into_iter()
            .map(|employee| (employee.id, employee.cost_center_id))
            .collect();
        let mut by_center: BTreeMap<Uuid, CenterCost> = BTreeMap::new();
        let mut partners: BTreeMap<Uuid, BTreeSet<Uuid>> = BTreeMap::new();
        let mut rows = Vec::with_capacity(costs.len());
        for cost in costs {
            let partner_id = month
                .get(&cost.employee_id)
                .map_or(Uuid::nil(), |figures| figures.partner_id);
            let field = fields
                .get(&cost.employee_id)
                .copied()
                .flatten()
                .filter(|center| live.contains(center));
            let split = effective(
                &allocations,
                cost.employee_id,
                competence,
                field,
                admin,
                &removed,
            );
            for (center, amount) in allocate(cost.cost, &split.split) {
                let entry = by_center.entry(center).or_default();
                entry.amount += amount;
                entry.pending |= split.pending;
                if amount != 0 {
                    partners.entry(center).or_default().insert(partner_id);
                }
            }
            rows.push(CostRow {
                partner_id,
                pending: split.pending,
                cost,
            });
        }
        for (center, partners) in &partners {
            by_center.entry(*center).or_default().people = partners.len();
        }
        Ok(MonthCosts {
            competence,
            estimated: charges.fgts_actual.is_none()
                || charges.monthly.actual.employer_previdenciario.is_none()
                || charges
                    .thirteenth
                    .is_some_and(|group| group.actual.employer_previdenciario.is_none()),
            employees: rows,
            centers: by_center,
            partners,
        })
    }

    pub(crate) async fn by_field(
        &self,
        company_id: Uuid,
        from: Competence,
        to: Competence,
    ) -> Result<Vec<FieldCost>, UseCaseError> {
        if to < from {
            return Err(DomainError::Invalid {
                field: "to",
                message: "O mês final não pode ser antes do inicial.".to_string(),
            }
            .into());
        }
        if to
            .months_before(MAX_FIELD_MONTHS - 1)
            .is_some_and(|earliest| from < earliest)
        {
            return Err(DomainError::Invalid {
                field: "to",
                message: format!("O período vai até {MAX_FIELD_MONTHS} meses."),
            }
            .into());
        }
        let fields: BTreeMap<Uuid, Uuid> = self
            .sources
            .cost_centers
            .list_with_removed(company_id)
            .await?
            .iter()
            .filter_map(|center| Some((center.id(), center.field_id()?)))
            .collect();
        let mut found = Vec::new();
        let mut next = (!fields.is_empty()).then_some(from);
        while let Some(competence) = next.filter(|competence| *competence <= to) {
            let costs = self.month(company_id, competence).await?;
            let mut month: BTreeMap<Uuid, (i64, BTreeSet<Uuid>)> = BTreeMap::new();
            for (center, partners) in &costs.partners {
                let Some(field_id) = fields.get(center) else {
                    continue;
                };
                let (amount, people) = month.entry(*field_id).or_default();
                *amount += costs.centers.get(center).map_or(0, |cost| cost.amount);
                people.extend(partners);
            }
            found.extend(
                month
                    .into_iter()
                    .map(|(field_id, (amount, people))| FieldCost {
                        field_id,
                        month: competence.first_day(),
                        amount: if people.len() == 1 {
                            FieldAmount::OnePerson(amount)
                        } else {
                            FieldAmount::People(amount)
                        },
                    }),
            );
            next = competence.next();
        }
        Ok(found)
    }

    pub async fn employees(
        &self,
        actor: &Actor,
        request: GetEmployerCostsRequest,
    ) -> Result<MonthCosts, UseCaseError> {
        actor.require(PAYROLL_READ)?;
        let competence = Competence::new("competence", request.competence)?;
        self.month(actor.company_id(), competence).await
    }

    pub async fn by_sector(
        &self,
        actor: &Actor,
        request: GetEmployerCostsRequest,
    ) -> Result<SectorCosts, UseCaseError> {
        let costs = self.cost_centers(actor, request).await?;
        let sees_pay = actor.has(PAYROLL_READ);
        let mut sectors: Vec<SectorCost> = self
            .sources
            .cost_centers
            .list_with_removed(actor.company_id())
            .await?
            .into_iter()
            .filter_map(|cost_center| {
                let cost = costs.centers.get(&cost_center.id())?;
                let single_person = cost.people == 1;
                Some(SectorCost {
                    amount: (sees_pay || !single_person).then_some(cost.amount),
                    single_person,
                    pending: cost.pending,
                    cost_center,
                })
            })
            .collect();
        sectors.sort_by(|a, b| {
            let key = |sector: &SectorCost| {
                (
                    sector.cost_center.name().key_str().to_string(),
                    sector.cost_center.id(),
                )
            };
            key(a).cmp(&key(b))
        });
        Ok(SectorCosts {
            competence: costs.competence,
            estimated: costs.estimated,
            total: sectors.iter().filter_map(|sector| sector.amount).sum(),
            hidden: sectors
                .iter()
                .filter(|sector| sector.amount.is_none())
                .count(),
            sectors,
        })
    }

    pub async fn cost_centers(
        &self,
        actor: &Actor,
        request: GetEmployerCostsRequest,
    ) -> Result<MonthCosts, UseCaseError> {
        require_any(actor, &[PAYROLL_SUMMARY_READ, PAYROLL_READ])?;
        let competence = Competence::new("competence", request.competence)?;
        let mut costs = self.month(actor.company_id(), competence).await?;
        if !actor.has(PAYROLL_READ) {
            costs.employees.clear();
            costs.partners.clear();
        }
        Ok(costs)
    }
}
