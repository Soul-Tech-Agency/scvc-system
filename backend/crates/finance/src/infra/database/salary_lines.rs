use serde::{Deserialize, Serialize};
use shared_kernel::RepositoryError;
use sqlx::types::Json;

use super::corrupt;
use crate::enterprise::value_objects::salary_line::{SalaryLine, SalaryLineKind};

/// One line of `finance.employee_payments.salary_lines`.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct SalaryLineRow {
    pub name: String,
    pub kind: String,
    pub amount: i64,
    pub notes: Option<String>,
}

pub(super) fn to_json(lines: &[SalaryLine]) -> Json<Vec<SalaryLineRow>> {
    Json(
        lines
            .iter()
            .map(|line| SalaryLineRow {
                name: line.name().to_string(),
                kind: line.kind().as_str().to_string(),
                amount: line.amount(),
                notes: line.notes().map(str::to_string),
            })
            .collect(),
    )
}

pub(super) fn restore(rows: Vec<SalaryLineRow>) -> Result<Vec<SalaryLine>, RepositoryError> {
    rows.into_iter()
        .map(|row| {
            let kind = SalaryLineKind::parse(&row.kind).map_err(corrupt)?;
            SalaryLine::new(&row.name, kind, row.amount, row.notes.as_deref()).map_err(corrupt)
        })
        .collect()
}
