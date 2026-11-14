pub mod correct;
pub mod diff;
pub mod draft_defaults;
pub mod get;
pub mod list;
pub mod record;
pub mod reverse;

use std::collections::HashMap;

use serde_json::{Value, json};
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::run::{
    Bases, EmployeeInput, JOB_TITLE_MESSAGE, LineInput, Run, RunEmployee, RunVersion, RunWarning,
    Totals,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RubricLineInput {
    pub rubric_id: Uuid,
    pub reference: Option<i64>,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunEmployeeInput {
    pub employee_id: Uuid,
    pub job_title: Option<String>,
    pub base_salary: i64,
    pub monthly_hours: i32,
    pub inss_base: i64,
    pub fgts_base: i64,
    pub fgts_amount: i64,
    pub irrf_base: i64,
    pub lines: Vec<RubricLineInput>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportedTotalsInput {
    pub earnings: i64,
    pub deductions: i64,
    pub net: i64,
}

impl ReportedTotalsInput {
    pub fn parse(&self) -> Result<Totals, DomainError> {
        Totals::reported(self.earnings, self.deductions, self.net)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunDetail {
    pub run: Run,
    pub version: RunVersion,
    pub current_number: i32,
    pub totals: Totals,
    pub warnings: Vec<RunWarning>,
}

impl RunDetail {
    pub fn of(run: Run, version: RunVersion, current_number: i32) -> Self {
        Self {
            totals: version.totals(),
            warnings: version.warnings(),
            run,
            version,
            current_number,
        }
    }
}

fn invalid(message: String) -> UseCaseError {
    DomainError::Invalid {
        field: "employees",
        message,
    }
    .into()
}

fn job_title_of(
    input: &RunEmployeeInput,
    base: Option<&RunVersion>,
) -> Result<String, UseCaseError> {
    if let Some(job_title) = &input.job_title {
        return Ok(job_title.clone());
    }
    base.and_then(|version| {
        version
            .employees()
            .iter()
            .find(|employee| employee.employee_id() == input.employee_id)
            .map(|employee| employee.job_title().to_string())
    })
    .ok_or_else(|| {
        DomainError::Invalid {
            field: "job_title",
            message: JOB_TITLE_MESSAGE.to_string(),
        }
        .into()
    })
}

pub async fn build_employees(
    company_id: Uuid,
    inputs: &[RunEmployeeInput],
    base: Option<&RunVersion>,
    employee_directory: &dyn EmployeeDirectory,
    rubric_repository: &dyn RubricRepository,
) -> Result<Vec<RunEmployee>, UseCaseError> {
    let employee_ids: Vec<Uuid> = inputs.iter().map(|input| input.employee_id).collect();
    let partners: HashMap<Uuid, Uuid> = employee_directory
        .find_many(company_id, &employee_ids)
        .await?
        .into_iter()
        .map(|employee| (employee.id, employee.partner_id))
        .collect();
    let mut rubric_ids: Vec<Uuid> = inputs
        .iter()
        .flat_map(|input| input.lines.iter().map(|line| line.rubric_id))
        .collect();
    rubric_ids.sort();
    rubric_ids.dedup();
    let rubrics: HashMap<Uuid, _> = rubric_repository
        .find_many(company_id, &rubric_ids)
        .await?
        .into_iter()
        .map(|rubric| (rubric.id(), rubric))
        .collect();

    let mut employees = Vec::with_capacity(inputs.len());
    for (index, input) in inputs.iter().enumerate() {
        let position = index + 1;
        let partner_id = *partners.get(&input.employee_id).ok_or_else(|| {
            invalid(format!(
                "O funcionário {position} não está cadastrado nesta empresa."
            ))
        })?;
        let mut lines = Vec::with_capacity(input.lines.len());
        for (line_index, line) in input.lines.iter().enumerate() {
            let rubric = rubrics.get(&line.rubric_id).ok_or_else(|| {
                invalid(format!(
                    "A rubrica da linha {} do funcionário {position} não está cadastrada.",
                    line_index + 1
                ))
            })?;
            if !rubric.usable() {
                return Err(invalid(format!(
                    "Rubrica {} inativa (funcionário {position}, linha {}).",
                    rubric.code(),
                    line_index + 1
                )));
            }
            lines.push(LineInput {
                rubric_id: rubric.id(),
                nature: rubric.nature(),
                reference: line.reference,
                amount: line.amount,
            });
        }
        employees.push(RunEmployee::new(EmployeeInput {
            employee_id: input.employee_id,
            partner_id,
            job_title: job_title_of(input, base)?,
            base_salary: input.base_salary,
            monthly_hours: input.monthly_hours,
            bases: Bases {
                inss_base: input.inss_base,
                fgts_base: input.fgts_base,
                fgts_amount: input.fgts_amount,
                irrf_base: input.irrf_base,
            },
            lines,
        })?);
    }
    Ok(employees)
}

pub fn version_json(run: &Run, version: &RunVersion) -> Value {
    json!({
        "run_id": run.id(),
        "competence": run.competence().first_day(),
        "run_type": run.run_type().as_str(),
        "label": run.label(),
        "number": version.number(),
        "kind": version.kind().as_str(),
        "source": version.source().as_str(),
        "import_id": version.import_id(),
        "reported": version.reported().map(|totals| json!({
            "earnings": totals.earnings,
            "deductions": totals.deductions,
            "net": totals.net,
        })),
        "reason": version.reason(),
        "employees": version.employees().iter().map(|employee| json!({
            "id": employee.id(),
            "employee_id": employee.employee_id(),
            "partner_id": employee.partner_id(),
            "job_title": employee.job_title(),
            "base_salary": employee.base_salary(),
            "monthly_hours": employee.monthly_hours(),
            "inss_base": employee.bases().inss_base,
            "fgts_base": employee.bases().fgts_base,
            "fgts_amount": employee.bases().fgts_amount,
            "irrf_base": employee.bases().irrf_base,
            "lines": employee.lines().iter().map(|line| json!({
                "rubric_id": line.rubric_id(),
                "nature": line.nature().as_str(),
                "reference": line.reference(),
                "amount": line.amount(),
                "position": line.position(),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

pub fn personal_fields(version: &RunVersion) -> Vec<String> {
    let mut fields = vec![
        "/label".to_string(),
        "/reason".to_string(),
        "/reported/earnings".to_string(),
        "/reported/deductions".to_string(),
        "/reported/net".to_string(),
    ];
    for (index, employee) in version.employees().iter().enumerate() {
        for field in [
            "job_title",
            "base_salary",
            "monthly_hours",
            "inss_base",
            "fgts_base",
            "fgts_amount",
            "irrf_base",
        ] {
            fields.push(format!("/employees/{index}/{field}"));
        }
        for line in 0..employee.lines().len() {
            fields.push(format!("/employees/{index}/lines/{line}/reference"));
            fields.push(format!("/employees/{index}/lines/{line}/amount"));
        }
    }
    fields
}

pub fn subjects(versions: &[&RunVersion]) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = versions
        .iter()
        .flat_map(|version| version.employees().iter().map(RunEmployee::partner_id))
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

pub fn run_changed() -> UseCaseError {
    conflict(
        "run_changed",
        "A folha mudou desde que você a abriu. Abra de novo e refaça a correção.",
    )
}

#[derive(Clone)]
pub struct SnapshotSources {
    pub allocations: std::sync::Arc<
        dyn crate::application::repositories::traits::allocation_repository::AllocationRepository,
    >,
    pub cost_centers: std::sync::Arc<
        dyn crate::application::repositories::traits::cost_center_repository::CostCenterRepository,
    >,
}

pub async fn snapshots(
    company_id: Uuid,
    competence: crate::enterprise::value_objects::competence::Competence,
    employees: &[RunEmployee],
    sources: Option<&SnapshotSources>,
    employee_directory: &dyn EmployeeDirectory,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<Vec<crate::enterprise::entities::allocation::Allocation>, UseCaseError> {
    use chrono::Datelike;

    use crate::enterprise::entities::allocation::{Allocation, AllocationSplit};
    use crate::enterprise::services::allocation::needs_snapshot;
    use crate::enterprise::value_objects::competence::Competence;
    use crate::enterprise::value_objects::kinds::{AllocationOrigin, AllocationScope};

    let Some(sources) = sources else {
        return Ok(Vec::new());
    };
    let today = now
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive();
    if competence > Competence::of(today.year(), today.month())? {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = employees.iter().map(RunEmployee::employee_id).collect();
    let allocations = sources.allocations.list(company_id, Some(&ids)).await?;
    let centers = sources.cost_centers.list(company_id).await?;
    let live: Vec<Uuid> = centers.iter().map(|center| center.id()).collect();
    let administrative = crate::application::usecases::allocation::administrative(&centers);
    let fields: HashMap<Uuid, Option<Uuid>> = employee_directory
        .find_many(company_id, &ids)
        .await?
        .into_iter()
        .map(|employee| (employee.id, employee.cost_center_id))
        .collect();
    Ok(ids
        .into_iter()
        .filter(|id| needs_snapshot(&allocations, *id, competence))
        .filter_map(|id| {
            let field = fields
                .get(&id)
                .copied()
                .flatten()
                .filter(|center| live.contains(center));
            let (center, origin) = match (field, administrative) {
                (Some(center), _) => (center, AllocationOrigin::EmployeeField),
                (None, Some(center)) => (center, AllocationOrigin::Fallback),
                (None, None) => return None,
            };
            Some(Allocation::new(
                company_id,
                id,
                AllocationScope::Month,
                competence,
                origin,
                AllocationSplit::whole(center),
                Uuid::nil(),
                now,
            ))
        })
        .collect())
}
