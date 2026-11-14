pub mod commit;
pub mod problems;
pub mod template;
pub mod validate;

use serde_json::{Value, json};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::import::csv::Table;
use crate::application::import::template::{ImportContext, build_draft};
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::usecases::run::build_employees;
use crate::enterprise::entities::import::{Import, Mapping, Problem};
use crate::enterprise::entities::rubric::Rubric;
use crate::enterprise::entities::run::{RunEmployee, Totals};
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::RunType;

pub struct Sources<'a> {
    pub rubrics: &'a dyn RubricRepository,
    pub partners: &'a dyn PartnerDirectory,
    pub employees: &'a dyn EmployeeDirectory,
}

pub struct Draft {
    pub employees: Vec<RunEmployee>,
    pub problems: Vec<Problem>,
}

impl Draft {
    pub fn totals(&self) -> Totals {
        self.employees
            .iter()
            .map(RunEmployee::totals)
            .fold(Totals::default(), |sum, totals| Totals {
                earnings: sum.earnings + totals.earnings,
                deductions: sum.deductions + totals.deductions,
                net: sum.net + totals.net,
            })
    }
}

pub async fn draft(
    company_id: Uuid,
    table: &Table,
    mapping: &Mapping,
    competence: Competence,
    run_type: RunType,
    sources: &Sources<'_>,
) -> Result<Draft, UseCaseError> {
    let rubrics: Vec<Rubric> = sources
        .rubrics
        .list(company_id)
        .await?
        .into_iter()
        .map(|usage| usage.rubric)
        .collect();
    let context = ImportContext {
        company_id,
        competence,
        run_type,
        mapping,
        rubrics: &rubrics,
        partners: sources.partners,
        employees: sources.employees,
    };
    let (inputs, mut problems) = build_draft(table, &context).await?;
    let mut employees = Vec::new();
    if !problems.iter().any(Problem::is_error) {
        match build_employees(
            company_id,
            &inputs,
            None,
            sources.employees,
            sources.rubrics,
        )
        .await
        {
            Ok(built) => employees = built,
            Err(UseCaseError::Domain(error)) => {
                problems.push(Problem::error(None, None, "invalid", error.to_string()))
            }
            Err(other) => return Err(other),
        }
    }
    Ok(Draft {
        employees,
        problems,
    })
}

pub fn problems_json(problems: &[Problem]) -> Value {
    Value::Array(
        problems
            .iter()
            .map(|problem| {
                json!({
                    "row": problem.row,
                    "column": problem.column,
                    "code": problem.code,
                    "severity": problem.severity.as_str(),
                    "message": problem.message,
                })
            })
            .collect(),
    )
}

pub fn import_json(import: &Import) -> Value {
    json!({
        "id": import.id(),
        "format": import.format().as_str(),
        "file_id": import.file_id(),
        "mapping_id": import.mapping_id(),
        "mapping": import.mapping().to_columns(),
        "run_type": import.run_type().as_str(),
        "competence": import.competence().first_day(),
        "status": import.status().as_str(),
        "problems": import.problems().len(),
    })
}

#[cfg(test)]
pub(crate) mod tests;
