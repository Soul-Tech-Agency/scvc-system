//! The amount in force for a reference month (#74 S3, ADR 0015 Change 1, AC-46).
//!
//! `employee_salaries.amount` is the latest amount. After a raise from a start reference
//! month the amount that applied before is kept here, as rows `(until, amount)` that hold for
//! the reference months before `until`.

use super::month::Month;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SalaryHistory {
    /// Ascending by `until`; at most one row per month.
    rows: Vec<(Month, i64)>,
    /// Reference months a newer version stopped: `(first, last)`, open without a last one.
    stops: Vec<(Month, Option<Month>)>,
}

impl SalaryHistory {
    pub fn new(mut rows: Vec<(Month, i64)>) -> Self {
        rows.sort_by_key(|(until, _)| *until);
        Self {
            rows,
            stops: Vec::new(),
        }
    }

    pub fn with_stops(self, stops: Vec<(Month, Option<Month>)>) -> Self {
        Self { stops, ..self }
    }

    pub fn is_stopped(&self, reference: Month) -> bool {
        self.stops
            .iter()
            .any(|(first, last)| *first <= reference && last.is_none_or(|last| reference <= last))
    }

    pub fn rows(&self) -> &[(Month, i64)] {
        &self.rows
    }

    /// The amount of the reference month `reference`: the row with the smallest `until`
    /// after it, else the `current` amount.
    pub fn amount_for(&self, reference: Month, current: i64) -> i64 {
        self.rows
            .iter()
            .find(|(until, _)| *until > reference)
            .map_or(current, |(_, amount)| *amount)
    }

    /// The history after a change of the amount from `start` on, from `current` to
    /// `new_amount` (Delta A.1, A1): `old(start - 1)` first, then the rows from `start` on go,
    /// and the old amount is kept for the months before `start` when it differs.
    pub fn raised(&self, current: i64, start: Month, new_amount: i64) -> Self {
        let before = self.amount_for(start.previous(), current);
        let mut rows: Vec<(Month, i64)> = self
            .rows
            .iter()
            .copied()
            .filter(|(until, _)| *until < start)
            .collect();
        if before != new_amount {
            rows.push((start, before));
        }
        Self {
            rows,
            stops: self.stops.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn month(text: &str) -> Month {
        Month::parse(text).unwrap()
    }

    fn rows(history: &SalaryHistory) -> Vec<(String, i64)> {
        history
            .rows()
            .iter()
            .map(|(until, amount)| (until.label(), *amount))
            .collect()
    }

    fn pairs(values: &[(&str, i64)]) -> Vec<(String, i64)> {
        values
            .iter()
            .map(|(month, amount)| (month.to_string(), *amount))
            .collect()
    }

    #[test]
    fn a_stop_covers_its_months_and_survives_a_raise() {
        let history = SalaryHistory::default()
            .with_stops(vec![
                (month("2026-02"), Some(month("2026-03"))),
                (month("2026-06"), None),
            ])
            .raised(100, month("2026-04"), 150);

        let stopped: Vec<bool> = ["2026-01", "2026-02", "2026-03", "2026-04", "2027-01"]
            .iter()
            .map(|text| history.is_stopped(month(text)))
            .collect();

        assert_eq!(stopped, [false, true, true, false, true]);
    }

    #[test]
    fn without_history_every_month_has_the_current_amount() {
        let history = SalaryHistory::default();

        assert_eq!(history.amount_for(month("2026-01"), 100), 100);
        assert_eq!(history.amount_for(month("2030-01"), 100), 100);
    }

    /// The Database Architect's case 1: a first raise from March, 100 to 150.
    #[test]
    fn a_first_raise_keeps_the_old_amount_before_its_start() {
        let history = SalaryHistory::default().raised(100, month("2026-03"), 150);

        assert_eq!(rows(&history), pairs(&[("2026-03", 100)]));
        assert_eq!(history.amount_for(month("2026-02"), 150), 100);
        assert_eq!(history.amount_for(month("2026-03"), 150), 150);
    }

    /// Case 2: a second raise from June, 150 to 200.
    #[test]
    fn a_second_raise_adds_a_row() {
        let first = SalaryHistory::default().raised(100, month("2026-03"), 150);

        let second = first.raised(150, month("2026-06"), 200);

        assert_eq!(rows(&second), pairs(&[("2026-03", 100), ("2026-06", 150)]));
        assert_eq!(second.amount_for(month("2026-05"), 200), 150);
        assert_eq!(second.amount_for(month("2026-06"), 200), 200);
    }

    /// Case 3: a retroactive change from April, 200 to 180, wins from its start on.
    #[test]
    fn a_change_from_an_earlier_start_wins_from_it_on() {
        let second = SalaryHistory::new(vec![(month("2026-03"), 100), (month("2026-06"), 150)]);

        let third = second.raised(200, month("2026-04"), 180);

        assert_eq!(rows(&third), pairs(&[("2026-03", 100), ("2026-04", 150)]));
        assert_eq!(third.amount_for(month("2026-03"), 180), 150);
        assert_eq!(third.amount_for(month("2026-04"), 180), 180);
    }

    /// Case 4: the same month again, 150 to 170, replaces the row of that month.
    #[test]
    fn the_same_start_month_again_replaces_its_row() {
        let history = SalaryHistory::new(vec![(month("2026-03"), 100), (month("2026-04"), 150)]);

        let again = history.raised(180, month("2026-03"), 170);

        assert_eq!(rows(&again), pairs(&[("2026-03", 100)]));
        assert_eq!(again.amount_for(month("2026-03"), 170), 170);
    }

    /// Case 5: a change to the amount already in force inserts nothing and deletes the later
    /// rows.
    #[test]
    fn a_change_to_the_amount_in_force_inserts_nothing() {
        let history = SalaryHistory::new(vec![(month("2026-03"), 100), (month("2026-06"), 150)]);

        let same = history.raised(200, month("2026-04"), 150);

        assert_eq!(rows(&same), pairs(&[("2026-03", 100)]));
        assert_eq!(same.amount_for(month("2026-04"), 150), 150);
    }
}
