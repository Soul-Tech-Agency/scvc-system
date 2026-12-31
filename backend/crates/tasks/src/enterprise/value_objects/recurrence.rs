use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate};
use shared_kernel::DomainError;

const EVERY_DAYS: &str = "Informe a cada quantos dias, de 2 a 365.";
const WEEKDAYS: &str = "Escolha pelo menos um dia da semana.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RecurrenceKind {
    Daily,
    EveryNDays,
    Weekly,
}

text_enum!(RecurrenceKind, "recurrence", "Escolha quando a rotina se repete: todo dia, a cada tantos dias ou em dias da semana.", {
    Daily => "daily",
    EveryNDays => "every_n_days",
    Weekly => "weekly",
});

#[derive(Debug, Clone, PartialEq, Eq)]
enum Rule {
    Daily,
    EveryNDays(i32),
    /// From 1 (Monday) to 7 (Sunday), in order, each once.
    Weekly(Vec<i32>),
}

/// The days a routine is due, counted from its `start_date`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recurrence(Rule);

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

impl Recurrence {
    /// What doesn't belong to its kind is left out.
    pub fn new(
        kind: RecurrenceKind,
        every_days: Option<i32>,
        weekdays: &[i32],
    ) -> Result<Self, DomainError> {
        Ok(Self(match kind {
            RecurrenceKind::Daily => Rule::Daily,
            RecurrenceKind::EveryNDays => Rule::EveryNDays(
                every_days
                    .filter(|days| (2..=365).contains(days))
                    .ok_or_else(|| invalid("every_days", EVERY_DAYS))?,
            ),
            RecurrenceKind::Weekly => {
                let weekdays: BTreeSet<i32> = weekdays.iter().copied().collect();
                if weekdays.is_empty() || weekdays.iter().any(|day| !(1..=7).contains(day)) {
                    return Err(invalid("weekdays", WEEKDAYS));
                }
                Rule::Weekly(weekdays.into_iter().collect())
            }
        }))
    }

    pub fn kind(&self) -> RecurrenceKind {
        match self.0 {
            Rule::Daily => RecurrenceKind::Daily,
            Rule::EveryNDays(_) => RecurrenceKind::EveryNDays,
            Rule::Weekly(_) => RecurrenceKind::Weekly,
        }
    }

    pub fn every_days(&self) -> Option<i32> {
        match self.0 {
            Rule::EveryNDays(days) => Some(days),
            Rule::Daily | Rule::Weekly(_) => None,
        }
    }

    pub fn weekdays(&self) -> &[i32] {
        match &self.0 {
            Rule::Weekly(weekdays) => weekdays,
            Rule::Daily | Rule::EveryNDays(_) => &[],
        }
    }

    pub fn is_due(&self, start_date: NaiveDate, day: NaiveDate) -> bool {
        let since = (day - start_date).num_days();
        since >= 0
            && match &self.0 {
                Rule::Daily => true,
                Rule::EveryNDays(days) => since % i64::from(*days) == 0,
                Rule::Weekly(weekdays) => {
                    weekdays.contains(&(day.weekday().number_from_monday() as i32))
                }
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn october(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, day).unwrap()
    }

    fn due_in_october(recurrence: &Recurrence, start_date: NaiveDate) -> Vec<u32> {
        (1..=31)
            .filter(|day| recurrence.is_due(start_date, october(*day)))
            .collect()
    }

    fn refusal(result: Result<Recurrence, DomainError>) -> (&'static str, String) {
        match result {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn round_trips_through_its_stored_text() {
        for kind in RecurrenceKind::ALL {
            assert_eq!(kind.as_str().parse::<RecurrenceKind>().unwrap(), *kind);
        }
    }

    #[test]
    fn every_day_from_the_start() {
        let daily = Recurrence::new(RecurrenceKind::Daily, None, &[]).unwrap();

        assert_eq!(due_in_october(&daily, october(29)), [29, 30, 31]);
    }

    #[test]
    fn every_three_days_is_counted_from_the_start() {
        let every_three = Recurrence::new(RecurrenceKind::EveryNDays, Some(3), &[]).unwrap();

        assert_eq!(
            due_in_october(&every_three, october(17)),
            [17, 20, 23, 26, 29]
        );
    }

    #[test]
    fn mondays_and_thursdays_from_a_saturday_start_on_the_next_monday() {
        let weekly = Recurrence::new(RecurrenceKind::Weekly, None, &[4, 1, 4]).unwrap();

        assert_eq!(weekly.weekdays(), [1, 4]);
        assert_eq!(due_in_october(&weekly, october(17)), [19, 22, 26, 29]);
    }

    #[test]
    fn sunday_is_the_seventh_day() {
        let sundays = Recurrence::new(RecurrenceKind::Weekly, None, &[7]).unwrap();

        assert_eq!(due_in_october(&sundays, october(17)), [18, 25]);
    }

    #[test]
    fn every_so_many_days_goes_from_2_to_365() {
        for days in [None, Some(0), Some(1), Some(366), Some(-3)] {
            assert_eq!(
                refusal(Recurrence::new(RecurrenceKind::EveryNDays, days, &[])),
                ("every_days", EVERY_DAYS.to_string())
            );
        }
        for days in [2, 365] {
            let recurrence = Recurrence::new(RecurrenceKind::EveryNDays, Some(days), &[]).unwrap();
            assert_eq!(recurrence.every_days(), Some(days));
        }
    }

    #[test]
    fn weekly_needs_at_least_one_day_of_the_week() {
        for weekdays in [vec![], vec![0], vec![8], vec![1, 9]] {
            assert_eq!(
                refusal(Recurrence::new(RecurrenceKind::Weekly, None, &weekdays)),
                ("weekdays", WEEKDAYS.to_string())
            );
        }
    }

    #[test]
    fn what_does_not_belong_to_the_kind_is_left_out() {
        let daily = Recurrence::new(RecurrenceKind::Daily, Some(3), &[1]).unwrap();

        assert_eq!(daily.kind(), RecurrenceKind::Daily);
        assert_eq!(daily.every_days(), None);
        assert!(daily.weekdays().is_empty());
    }
}
