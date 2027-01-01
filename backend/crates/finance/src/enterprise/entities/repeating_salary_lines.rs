//! What is added to and taken off an employee's automatic salary every month (FOL F5, FOL-34).

use chrono::NaiveDate;
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::calendar::first_of_month;
use crate::enterprise::value_objects::salary_line::{MAX_SALARY_LINES, SalaryLine, SalaryLineKind};
use crate::enterprise::value_objects::text::NOTES;
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatingValue {
    Amount(i64),
    /// Of the month's gross salary.
    Rate(WithholdingRate),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepeatingLine {
    pub name: String,
    pub kind: SalaryLineKind,
    pub value: RepeatingValue,
    pub notes: Option<String>,
    pub last_month: Option<NaiveDate>,
}

impl RepeatingLine {
    fn of_gross(&self, gross: i64) -> Result<SalaryLine, DomainError> {
        let notes = self.notes.as_deref();
        match self.value {
            RepeatingValue::Amount(amount) => {
                SalaryLine::restore(&self.name, self.kind, amount, notes).map(SalaryLine::repeated)
            }
            RepeatingValue::Rate(rate) => {
                SalaryLine::of_rate(&self.name, self.kind, rate, gross, notes)
            }
        }
    }
}

/// The lines that hold from `first_month` until the next period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepeatingPeriod {
    pub first_month: NaiveDate,
    pub lines: Vec<RepeatingLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepeatingSalaryLines {
    company_id: Uuid,
    employee_id: Uuid,
    version: i64,
    periods: Vec<RepeatingPeriod>,
}

impl RepeatingSalaryLines {
    pub fn new(company_id: Uuid, employee_id: Uuid) -> Self {
        Self::restore(company_id, employee_id, 0, Vec::new())
    }

    pub fn restore(
        company_id: Uuid,
        employee_id: Uuid,
        version: i64,
        periods: Vec<RepeatingPeriod>,
    ) -> Self {
        Self {
            company_id,
            employee_id,
            version,
            periods,
        }
    }

    #[cfg(test)]
    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn employee_id(&self) -> Uuid {
        self.employee_id
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn periods(&self) -> &[RepeatingPeriod] {
        &self.periods
    }

    #[cfg(test)]
    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self
    }

    /// From `first_month` on, `lines` take the place of everything set; earlier months keep
    /// theirs.
    pub fn change_from(
        &mut self,
        first_month: NaiveDate,
        lines: Vec<RepeatingLine>,
    ) -> Result<(), DomainError> {
        if lines.len() > MAX_SALARY_LINES {
            return Err(DomainError::Invalid {
                field: "lines",
                message: format!("Informe no máximo {MAX_SALARY_LINES} linhas."),
            });
        }
        let first_month = first_of_month(first_month);
        for line in &lines {
            line.of_gross(1)?;
            NOTES.optional(line.notes.as_deref())?;
            if line.last_month.is_some_and(|last| last < first_month) {
                return Err(DomainError::Invalid {
                    field: "last_month",
                    message: "O último mês não pode ser antes do primeiro.".to_string(),
                });
            }
        }
        self.periods
            .retain(|period| period.first_month < first_month);
        let same = match self.periods.last() {
            Some(period) => period.lines == lines,
            None => lines.is_empty(),
        };
        if !same {
            self.periods.push(RepeatingPeriod { first_month, lines });
        }
        Ok(())
    }

    /// The lines of one month's salary, the rates over its gross.
    pub fn lines_of(&self, month: NaiveDate, gross: i64) -> Result<Vec<SalaryLine>, DomainError> {
        self.periods
            .iter()
            .rfind(|period| period.first_month <= month)
            .into_iter()
            .flat_map(|period| &period.lines)
            .filter(|line| line.last_month.is_none_or(|last| last >= month))
            .map(|line| line.of_gross(gross))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn month(text: &str) -> NaiveDate {
        format!("{text}-01").parse().unwrap()
    }

    fn line(name: &str, value: RepeatingValue, last_month: Option<&str>) -> RepeatingLine {
        RepeatingLine {
            name: name.to_string(),
            kind: SalaryLineKind::Deduct,
            value,
            notes: None,
            last_month: last_month.map(month),
        }
    }

    fn rate(text: &str) -> RepeatingValue {
        RepeatingValue::Rate(WithholdingRate::parse(text).unwrap())
    }

    fn amounts(set: &RepeatingSalaryLines, text: &str, gross: i64) -> Vec<i64> {
        set.lines_of(month(text), gross)
            .unwrap()
            .iter()
            .map(SalaryLine::amount)
            .collect()
    }

    #[test]
    fn a_change_holds_from_its_month_and_a_line_ends_after_its_last_one() {
        let mut set = RepeatingSalaryLines::new(Uuid::now_v7(), Uuid::now_v7());
        set.change_from(
            month("2026-10"),
            vec![
                line("Plano", RepeatingValue::Amount(5_000), None),
                line(
                    "Empréstimo",
                    RepeatingValue::Amount(20_000),
                    Some("2026-11"),
                ),
            ],
        )
        .unwrap();
        set.change_from(
            month("2027-01"),
            vec![line("Plano", RepeatingValue::Amount(6_000), None)],
        )
        .unwrap();

        assert!(amounts(&set, "2026-09", 300_000).is_empty());
        assert_eq!(amounts(&set, "2026-11", 300_000), [5_000, 20_000]);
        assert_eq!(amounts(&set, "2026-12", 300_000), [5_000]);
        assert_eq!(amounts(&set, "2027-02", 300_000), [6_000]);

        set.change_from(month("2026-12"), Vec::new()).unwrap();
        assert_eq!(set.periods().len(), 2);
        assert_eq!(amounts(&set, "2026-11", 300_000), [5_000, 20_000]);
        assert!(amounts(&set, "2027-02", 300_000).is_empty());
    }

    #[test]
    fn a_rate_is_of_the_gross_half_up_to_the_cent() {
        let mut set = RepeatingSalaryLines::new(Uuid::now_v7(), Uuid::now_v7());
        set.change_from(month("2026-10"), vec![line("Linha", rate("7.5"), None)])
            .unwrap();

        assert_eq!(amounts(&set, "2026-10", 300_000), [22_500]);
        assert_eq!(amounts(&set, "2026-10", 20), [2]);
        assert_eq!(amounts(&set, "2026-10", 19), [1]);
    }

    #[test]
    fn a_long_remark_makes_the_month_and_a_longer_one_is_refused() {
        let long = "é".repeat(10_000);
        let saved = [RepeatingValue::Amount(5_000), rate("7.5")].map(|value| RepeatingLine {
            notes: Some(long.clone()),
            ..line("Plano", value, None)
        });
        let mut set = RepeatingSalaryLines::restore(
            Uuid::now_v7(),
            Uuid::now_v7(),
            1,
            vec![RepeatingPeriod {
                first_month: month("2026-10"),
                lines: saved.to_vec(),
            }],
        );

        let read = set.lines_of(month("2026-10"), 300_000).unwrap();

        assert_eq!(read.len(), 2);
        assert!(read.iter().all(|line| line.notes() == Some(long.as_str())));
        for line in saved {
            let typed = RepeatingLine {
                notes: Some("é".repeat(10_001)),
                ..line
            };
            assert!(set.change_from(month("2026-11"), vec![typed]).is_err());
        }
    }

    #[test]
    fn refuses_an_end_before_the_start_and_an_empty_value() {
        let mut set = RepeatingSalaryLines::new(Uuid::now_v7(), Uuid::now_v7());
        for wrong in [
            line("Plano", RepeatingValue::Amount(1), Some("2026-09")),
            line("Plano", RepeatingValue::Amount(0), None),
            line(" ", rate("1"), None),
        ] {
            assert!(set.change_from(month("2026-10"), vec![wrong]).is_err());
        }
        assert!(set.periods().is_empty());
    }
}
