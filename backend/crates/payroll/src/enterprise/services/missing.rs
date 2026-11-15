use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate};

use crate::enterprise::value_objects::competence::Competence;

pub const MISSING_RUN_DAY: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmploymentSpan {
    pub registered: bool,
    pub admitted_on: NaiveDate,
    pub terminated_on: Option<NaiveDate>,
}

impl EmploymentSpan {
    fn active_in(&self, competence: Competence) -> bool {
        let first = competence.first_day();
        let last = competence.last_day().unwrap_or(NaiveDate::MAX);
        self.registered
            && self.admitted_on <= last
            && self.terminated_on.is_none_or(|end| end >= first)
    }
}

fn month_of(date: NaiveDate) -> Option<Competence> {
    Competence::of(date.year(), date.month()).ok()
}

pub fn missing_competences(
    today: NaiveDate,
    first_run: Option<Competence>,
    recorded_monthly: &BTreeSet<Competence>,
    employments: &[EmploymentSpan],
) -> Vec<Competence> {
    let Some(current) = month_of(today) else {
        return Vec::new();
    };
    let Some(previous) = current.months_before(1) else {
        return Vec::new();
    };
    let start = first_run.map_or(previous, |first| first.min(previous));
    let mut missing = Vec::new();
    let mut month = start;
    while month <= previous {
        let due = month
            .next()
            .and_then(|next| next.first_day().with_day(MISSING_RUN_DAY));
        let overdue = due.is_some_and(|due| today >= due);
        if overdue
            && !recorded_monthly.contains(&month)
            && employments.iter().any(|span| span.active_in(month))
        {
            missing.push(month);
        }
        match month.next() {
            Some(next) => month = next,
            None => break,
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;

    fn month(year: i32, month: u32) -> Competence {
        Competence::of(year, month).unwrap()
    }

    fn date(value: &str) -> NaiveDate {
        value.parse().unwrap()
    }

    fn worker(admitted: &str, terminated: Option<&str>) -> EmploymentSpan {
        EmploymentSpan {
            registered: true,
            admitted_on: date(admitted),
            terminated_on: terminated.map(date),
        }
    }

    #[test]
    fn without_runs_only_the_previous_month_is_checked_from_day_ten() {
        let staff = [worker("2020-01-01", None)];

        assert_eq!(
            missing_competences(date("2026-11-09"), None, &BTreeSet::new(), &staff),
            []
        );
        assert_eq!(
            missing_competences(date("2026-11-10"), None, &BTreeSet::new(), &staff),
            [month(2026, 10)]
        );
    }

    #[test]
    fn from_the_first_run_every_month_without_a_monthly_run_is_missing() {
        let staff = [worker("2020-01-01", None)];
        let recorded: BTreeSet<_> = [month(2026, 7), month(2026, 9)].into();

        assert_eq!(
            missing_competences(date("2026-11-20"), Some(month(2026, 7)), &recorded, &staff),
            [month(2026, 8), month(2026, 10)]
        );
    }

    #[test]
    fn a_month_without_an_active_registered_employee_is_not_missing() {
        let recorded = BTreeSet::new();
        let day_laborer = EmploymentSpan {
            registered: false,
            ..worker("2020-01-01", None)
        };

        assert_eq!(
            missing_competences(date("2026-11-20"), None, &recorded, &[day_laborer]),
            []
        );
        assert_eq!(
            missing_competences(
                date("2026-11-20"),
                None,
                &recorded,
                &[worker("2020-01-01", Some("2026-09-30"))]
            ),
            []
        );
        assert_eq!(
            missing_competences(
                date("2026-11-20"),
                None,
                &recorded,
                &[worker("2026-10-31", None)]
            ),
            [month(2026, 10)]
        );
        assert_eq!(
            missing_competences(
                date("2026-11-20"),
                None,
                &recorded,
                &[worker("2026-11-01", None)]
            ),
            []
        );
    }
}
