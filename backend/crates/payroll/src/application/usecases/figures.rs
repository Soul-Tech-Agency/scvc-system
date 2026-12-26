use std::collections::{BTreeMap, HashMap};

use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::charge_profile_repository::ChargeProfileRepository;
use crate::application::repositories::traits::guide_repository::GuideRepository;
use crate::application::repositories::traits::revenue_code_repository::RevenueCodeRepository;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::enterprise::entities::charge_profile::{ChargeProfile, in_effect};
use crate::enterprise::entities::guide::Guide;
use crate::enterprise::entities::run::{Run, RunVersion};
use crate::enterprise::services::charges::{ChargeBase, EstimatedCharges, estimate};
use crate::enterprise::services::cost::{Actual, GuideFacts, TitleFacts, actual};
use crate::enterprise::services::provisions::{MonthFacts, ProvisionRates, variable_average};
use crate::enterprise::value_objects::competence::Competence;
use chrono::Datelike;

use crate::enterprise::value_objects::kinds::{
    GuidePeriod, ManagementCategory, RubricNature, RunType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EmployeeFigures {
    pub partner_id: Uuid,
    pub earnings: i64,
    pub deductions: i64,
    pub employee_inss: i64,
    pub irrf: i64,
    pub vacation: i64,
    pub thirteenth: i64,
    pub variable: i64,
    pub inss_base: i64,
    pub inss_base_thirteenth: i64,
    pub employee_inss_thirteenth: i64,
    pub irrf_thirteenth: i64,
    pub fgts_base: i64,
    pub fgts_amount: i64,
    pub monthly_base_salary: Option<i64>,
}

impl EmployeeFigures {
    pub fn consumed(&self) -> i64 {
        self.vacation + self.thirteenth
    }
}

#[derive(Debug, Clone, Default)]
pub struct Catalog {
    rubrics: HashMap<Uuid, (ManagementCategory, bool)>,
}

impl Catalog {
    pub async fn load(
        rubrics: &dyn RubricRepository,
        company_id: Uuid,
    ) -> Result<Self, UseCaseError> {
        Ok(Self {
            rubrics: rubrics
                .list(company_id)
                .await?
                .into_iter()
                .map(|usage| {
                    (
                        usage.rubric.id(),
                        (usage.rubric.category(), usage.rubric.in_provision_average()),
                    )
                })
                .collect(),
        })
    }

    pub fn category(&self, rubric_id: Uuid) -> Option<ManagementCategory> {
        self.rubrics.get(&rubric_id).map(|(category, _)| *category)
    }

    fn averaged(&self, rubric_id: Uuid) -> bool {
        self.rubrics
            .get(&rubric_id)
            .is_some_and(|(_, averaged)| *averaged)
    }
}

pub fn figures_of(
    run: &Run,
    version: &RunVersion,
    catalog: &Catalog,
) -> BTreeMap<Uuid, EmployeeFigures> {
    let mut figures = BTreeMap::new();
    for employee in version.employees() {
        let thirteenth_second = run.run_type() == RunType::ThirteenthSecond;
        let monthly_social_security = !matches!(
            run.run_type(),
            RunType::ThirteenthFirst | RunType::ThirteenthSecond
        );
        let mut entry = EmployeeFigures {
            partner_id: employee.partner_id(),
            inss_base: if monthly_social_security {
                employee.bases().inss_base
            } else {
                0
            },
            inss_base_thirteenth: if thirteenth_second {
                employee.bases().inss_base
            } else {
                0
            },
            fgts_base: employee.bases().fgts_base,
            fgts_amount: employee.bases().fgts_amount,
            monthly_base_salary: (run.run_type() == RunType::Monthly)
                .then_some(employee.base_salary()),
            ..EmployeeFigures::default()
        };
        for line in employee.lines() {
            let category = catalog.category(line.rubric_id());
            match line.nature() {
                RubricNature::Earning => {
                    entry.earnings += line.amount();
                    match category {
                        Some(ManagementCategory::Vacation | ManagementCategory::VacationThird) => {
                            entry.vacation += line.amount();
                        }
                        Some(ManagementCategory::Thirteenth) => entry.thirteenth += line.amount(),
                        _ => {}
                    }
                    if run.run_type() == RunType::Monthly && catalog.averaged(line.rubric_id()) {
                        entry.variable += line.amount();
                    }
                }
                RubricNature::Deduction => {
                    entry.deductions += line.amount();
                    match (category, thirteenth_second, monthly_social_security) {
                        (Some(ManagementCategory::EmployeeInss), true, _) => {
                            entry.employee_inss_thirteenth += line.amount();
                        }
                        (Some(ManagementCategory::Irrf), true, _) => {
                            entry.irrf_thirteenth += line.amount();
                        }
                        (Some(ManagementCategory::EmployeeInss), _, true) => {
                            entry.employee_inss += line.amount();
                        }
                        (Some(ManagementCategory::Irrf), _, true) => entry.irrf += line.amount(),
                        _ => {}
                    }
                }
                RubricNature::Informative => {}
            }
        }
        figures.insert(employee.employee_id(), entry);
    }
    figures
}

pub fn merge(into: &mut EmployeeFigures, other: &EmployeeFigures) {
    into.partner_id = other.partner_id;
    into.earnings += other.earnings;
    into.deductions += other.deductions;
    into.employee_inss += other.employee_inss;
    into.irrf += other.irrf;
    into.vacation += other.vacation;
    into.thirteenth += other.thirteenth;
    into.variable += other.variable;
    into.inss_base += other.inss_base;
    into.inss_base_thirteenth += other.inss_base_thirteenth;
    into.employee_inss_thirteenth += other.employee_inss_thirteenth;
    into.irrf_thirteenth += other.irrf_thirteenth;
    into.fgts_base += other.fgts_base;
    into.fgts_amount += other.fgts_amount;
    if other.monthly_base_salary.is_some() {
        into.monthly_base_salary = other.monthly_base_salary;
    }
}

pub struct Ledger {
    pub runs: Vec<(Run, RunVersion)>,
    pub catalog: Catalog,
    pub profiles: Vec<ChargeProfile>,
}

#[derive(Default)]
struct EmployeeMonths {
    variable: BTreeMap<Competence, i64>,
    months: BTreeMap<Competence, (EmployeeFigures, Vec<(i64, i64)>)>,
}

pub struct LedgerSources<'a> {
    pub runs: &'a dyn RunRepository,
    pub rubrics: &'a dyn RubricRepository,
    pub profiles: &'a dyn ChargeProfileRepository,
}

impl Ledger {
    pub async fn load(
        sources: &LedgerSources<'_>,
        company_id: Uuid,
        from: Competence,
        to: Competence,
    ) -> Result<Self, UseCaseError> {
        let start = from.months_before(11).unwrap_or(from);
        Ok(Self {
            runs: sources.runs.month_versions(company_id, start, to).await?,
            catalog: Catalog::load(sources.rubrics, company_id).await?,
            profiles: sources.profiles.list(company_id).await?,
        })
    }

    pub fn month(&self, competence: Competence) -> BTreeMap<Uuid, EmployeeFigures> {
        let mut month: BTreeMap<Uuid, EmployeeFigures> = BTreeMap::new();
        for (run, version) in self
            .runs
            .iter()
            .filter(|(run, _)| run.competence() == competence)
        {
            for (employee_id, figures) in figures_of(run, version, &self.catalog) {
                merge(month.entry(employee_id).or_default(), &figures);
            }
        }
        month
    }

    pub fn profile(&self, competence: Competence) -> Option<&ChargeProfile> {
        in_effect(&self.profiles, competence)
    }

    pub fn rates(&self, competence: Competence) -> ProvisionRates {
        self.profile(competence)
            .map(ProvisionRates::of)
            .unwrap_or_default()
    }

    pub fn provision_months(
        &self,
        only: Option<Uuid>,
        from: Competence,
        to: Competence,
    ) -> BTreeMap<Uuid, Vec<MonthFacts>> {
        let mut employees: BTreeMap<Uuid, EmployeeMonths> = BTreeMap::new();
        for (run, version) in &self.runs {
            for (employee_id, figures) in figures_of(run, version, &self.catalog)
                .into_iter()
                .filter(|(employee_id, _)| only.is_none_or(|only| only == *employee_id))
            {
                let employee = employees.entry(employee_id).or_default();
                if run.run_type() == RunType::Monthly {
                    *employee.variable.entry(run.competence()).or_default() += figures.variable;
                }
                let entry = employee.months.entry(run.competence()).or_default();
                entry.1.push((figures.vacation, figures.thirteenth));
                merge(&mut entry.0, &figures);
            }
        }
        employees
            .into_iter()
            .map(|(employee_id, EmployeeMonths { variable, months })| {
                let facts = months
                    .into_iter()
                    .filter(|(competence, _)| *competence >= from && *competence <= to)
                    .map(|(competence, (figures, consumed))| {
                        let (average, counted) = variable_average(&variable, competence);
                        let monthly = figures.monthly_base_salary.is_some();
                        MonthFacts {
                            competence,
                            base_salary: figures.monthly_base_salary,
                            variable_average: if monthly { average } else { 0 },
                            months_counted: if monthly { counted } else { 0 },
                            consumed,
                            rates: self.rates(competence),
                        }
                    })
                    .collect();
                (employee_id, facts)
            })
            .collect()
    }

    pub fn consumption_of(&self, run: &Run, version: &RunVersion, employee_id: Uuid) -> (i64, i64) {
        figures_of(run, version, &self.catalog)
            .remove(&employee_id)
            .map_or((0, 0), |figures| (figures.vacation, figures.thirteenth))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideView {
    pub guide: Guide,
    pub facts: GuideFacts,
    pub titles: Vec<GuideTitleTotal>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuideTitleTotal {
    pub title_id: Uuid,
    pub total: Option<i64>,
    pub due_on: Option<chrono::NaiveDate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SocialSecurityGroup {
    pub estimated: EstimatedCharges,
    pub actual: Actual,
    pub employee_inss: i64,
    pub irrf: i64,
}

impl SocialSecurityGroup {
    pub fn employer_estimate(&self) -> i64 {
        self.estimated.employer_inss + self.estimated.rat + self.estimated.third_parties
    }
}

pub struct ChargesOfMonth {
    pub profile_found: bool,
    pub fgts_estimated: i64,
    pub fgts_actual: Option<i64>,
    pub monthly: SocialSecurityGroup,
    pub thirteenth: Option<SocialSecurityGroup>,
    pub guides: Vec<GuideView>,
}

fn group(
    profile: Option<&ChargeProfile>,
    bases: &[i64],
    guides: &[GuideFacts],
    employee_inss: i64,
    irrf: i64,
) -> Result<SocialSecurityGroup, UseCaseError> {
    let charge_bases: Vec<ChargeBase> = bases
        .iter()
        .map(|inss_base| ChargeBase {
            inss_base: *inss_base,
            fgts_base: 0,
        })
        .collect();
    let estimated = match profile {
        Some(profile) if !charge_bases.is_empty() => estimate(profile, &charge_bases)?,
        _ => EstimatedCharges::default(),
    };
    Ok(SocialSecurityGroup {
        estimated,
        actual: actual(guides, employee_inss, irrf),
        employee_inss,
        irrf,
    })
}

pub async fn charges_of_month(
    company_id: Uuid,
    competence: Competence,
    ledger: &Ledger,
    guides: &dyn GuideRepository,
    codes: &dyn RevenueCodeRepository,
    finance: &dyn FinanceDirectory,
) -> Result<ChargesOfMonth, UseCaseError> {
    let month = ledger.month(competence);
    let profile = ledger.profile(competence);
    let fgts_bases: Vec<ChargeBase> = month
        .values()
        .map(|figures| ChargeBase {
            inss_base: 0,
            fgts_base: figures.fgts_base,
        })
        .collect();
    let fgts_estimated = match profile {
        Some(profile) if !fgts_bases.is_empty() => estimate(profile, &fgts_bases)?.fgts,
        _ => 0,
    };
    let guides = guide_views(company_id, competence, guides, codes, finance).await?;
    let of_period = |period: GuidePeriod| -> Vec<GuideFacts> {
        guides
            .iter()
            .filter(|view| view.guide.period() == period)
            .map(|view| view.facts.clone())
            .collect()
    };
    let all: Vec<GuideFacts> = guides.iter().map(|view| view.facts.clone()).collect();
    let monthly_bases: Vec<i64> = month
        .values()
        .filter(|f| f.inss_base > 0)
        .map(|f| f.inss_base)
        .collect();
    let monthly = group(
        profile,
        &monthly_bases,
        &of_period(GuidePeriod::Monthly),
        month.values().map(|figures| figures.employee_inss).sum(),
        month.values().map(|figures| figures.irrf).sum(),
    )?;
    let thirteenth = if competence.first_day().month() == 12 {
        let bases: Vec<i64> = month
            .values()
            .filter(|f| f.inss_base_thirteenth > 0)
            .map(|f| f.inss_base_thirteenth)
            .collect();
        Some(group(
            profile,
            &bases,
            &of_period(GuidePeriod::Thirteenth),
            month
                .values()
                .map(|figures| figures.employee_inss_thirteenth)
                .sum(),
            month.values().map(|figures| figures.irrf_thirteenth).sum(),
        )?)
    } else {
        None
    };
    Ok(ChargesOfMonth {
        profile_found: profile.is_some(),
        fgts_estimated,
        fgts_actual: actual(&all, 0, 0).fgts,
        monthly,
        thirteenth,
        guides,
    })
}

pub async fn guide_views(
    company_id: Uuid,
    competence: Competence,
    guides: &dyn GuideRepository,
    codes: &dyn RevenueCodeRepository,
    finance: &dyn FinanceDirectory,
) -> Result<Vec<GuideView>, UseCaseError> {
    let guides = guides.list(company_id, competence).await?;
    let title_ids: Vec<Uuid> = guides
        .iter()
        .flat_map(|guide| guide.titles().iter().map(|title| title.title_id))
        .collect();
    let titles: HashMap<Uuid, _> = finance
        .titles_by_ids(company_id, &title_ids)
        .await?
        .into_iter()
        .map(|title| (title.id, title))
        .collect();
    let code_ids: Vec<Uuid> = guides
        .iter()
        .flat_map(|guide| guide.lines().iter().map(|line| line.revenue_code_id))
        .collect();
    let components: HashMap<Uuid, _> = codes
        .find_many(company_id, &code_ids)
        .await?
        .into_iter()
        .map(|code| (code.id(), code.component()))
        .collect();
    Ok(guides
        .into_iter()
        .map(|guide| {
            let facts = GuideFacts {
                kind: guide.kind(),
                lines: guide
                    .lines()
                    .iter()
                    .filter_map(|line| {
                        components
                            .get(&line.revenue_code_id)
                            .map(|component| (*component, line.amount))
                    })
                    .collect(),
                titles: guide
                    .titles()
                    .iter()
                    .map(|link| {
                        let title = titles.get(&link.title_id).filter(|title| !title.removed);
                        TitleFacts {
                            role: link.role,
                            total: title.map_or(0, |title| title.total),
                            removed: title.is_none(),
                        }
                    })
                    .collect(),
            };
            let totals = guide
                .titles()
                .iter()
                .map(|link| {
                    let title = titles.get(&link.title_id).filter(|title| !title.removed);
                    GuideTitleTotal {
                        title_id: link.title_id,
                        total: title.map(|title| title.total),
                        due_on: title.map(|title| title.due_on),
                    }
                })
                .collect();
            GuideView {
                guide,
                facts,
                titles: totals,
            }
        })
        .collect())
}
