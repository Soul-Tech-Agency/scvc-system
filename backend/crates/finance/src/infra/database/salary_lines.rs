use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::{DomainError, RepositoryError};
use sqlx::types::Json;

use super::corrupt;
use crate::enterprise::entities::repeating_salary_lines::{
    RepeatingLine, RepeatingPeriod, RepeatingValue,
};
use crate::enterprise::value_objects::salary_line::{SalaryLine, SalaryLineKind};
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;

/// One line of `finance.employee_payments.salary_lines`.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct SalaryLineRow {
    pub name: String,
    pub kind: String,
    pub amount: i64,
    pub notes: Option<String>,
    #[serde(default)]
    pub repeating: bool,
    /// Hundredths of a percent of the gross.
    #[serde(default)]
    pub rate: Option<i32>,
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
                repeating: line.is_repeating(),
                rate: line.rate().map(|rate| rate.hundredths()),
            })
            .collect(),
    )
}

/// Every salary with lines keeps its gross, and a rate's amount comes from it.
pub(super) fn restore(
    rows: Vec<SalaryLineRow>,
    gross: Option<i64>,
) -> Result<Vec<SalaryLine>, RepositoryError> {
    rows.into_iter()
        .map(|row| {
            let kind = SalaryLineKind::parse(&row.kind)?;
            let notes = row.notes.as_deref();
            if let Some(rate) = row.rate {
                let rate = WithholdingRate::new(rate)?;
                return SalaryLine::of_rate(
                    &row.name,
                    kind,
                    rate,
                    gross.unwrap_or_default(),
                    notes,
                );
            }
            let line = SalaryLine::restore(&row.name, kind, row.amount, notes)?;
            Ok(if row.repeating { line.repeated() } else { line })
        })
        .collect::<Result<_, DomainError>>()
        .map_err(corrupt)
}

/// One period of `finance.repeating_salary_lines.periods`.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct RepeatingPeriodRow {
    pub first_month: NaiveDate,
    pub lines: Vec<RepeatingLineRow>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct RepeatingLineRow {
    pub name: String,
    pub kind: String,
    pub amount: Option<i64>,
    /// Hundredths of a percent of the gross; the line has it or `amount`.
    pub rate: Option<i32>,
    pub notes: Option<String>,
    pub last_month: Option<NaiveDate>,
}

pub(super) fn periods_to_json(periods: &[RepeatingPeriod]) -> Json<Vec<RepeatingPeriodRow>> {
    let line = |line: &RepeatingLine| {
        let (amount, rate) = match line.value {
            RepeatingValue::Amount(amount) => (Some(amount), None),
            RepeatingValue::Rate(rate) => (None, Some(rate.hundredths())),
        };
        RepeatingLineRow {
            name: line.name.clone(),
            kind: line.kind.as_str().to_string(),
            amount,
            rate,
            notes: line.notes.clone(),
            last_month: line.last_month,
        }
    };
    Json(
        periods
            .iter()
            .map(|period| RepeatingPeriodRow {
                first_month: period.first_month,
                lines: period.lines.iter().map(line).collect(),
            })
            .collect(),
    )
}

pub(super) fn restore_periods(
    rows: Vec<RepeatingPeriodRow>,
) -> Result<Vec<RepeatingPeriod>, RepositoryError> {
    let line = |row: RepeatingLineRow| -> Result<RepeatingLine, DomainError> {
        Ok(RepeatingLine {
            kind: SalaryLineKind::parse(&row.kind)?,
            value: match row.rate {
                Some(rate) => RepeatingValue::Rate(WithholdingRate::new(rate)?),
                None => RepeatingValue::Amount(row.amount.unwrap_or_default()),
            },
            name: row.name,
            notes: row.notes,
            last_month: row.last_month,
        })
    };
    rows.into_iter()
        .map(|row| {
            Ok(RepeatingPeriod {
                first_month: row.first_month,
                lines: row
                    .lines
                    .into_iter()
                    .map(line)
                    .collect::<Result<_, DomainError>>()?,
            })
        })
        .collect::<Result<_, DomainError>>()
        .map_err(corrupt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_line_reads_a_remark_longer_than_what_can_be_typed() {
        let read = |notes: String| {
            let row = |rate| SalaryLineRow {
                name: "INSS".to_string(),
                kind: "deduct".to_string(),
                amount: 25_000,
                notes: Some(notes.clone()),
                repeating: false,
                rate,
            };
            restore(vec![row(None), row(Some(750))], Some(300_000))
        };
        let long = "é".repeat(10_000);

        let lines = read(long.clone()).unwrap();

        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|line| line.notes() == Some(long.as_str())));
        assert!(read("a".repeat(10_001)).is_err());
    }
}
