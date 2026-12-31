use chrono::{Datelike, Days, Months, NaiveDate};
use shared_kernel::DomainError;

use crate::enterprise::value_objects::period::DatePeriod;

/// A leap year, both ends counted (ADR 0020 Decision 4).
pub const MAX_DAYS: i64 = 366;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateRange {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

/// The period of an expense report and its two comparisons, all computed by the server
/// (ADR 0020 Decision 4, Q-5 (a), Q-9 (a)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpensePeriods {
    period: DateRange,
    previous: DateRange,
    year_before: DateRange,
    compared_until: Option<NaiveDate>,
}

impl ExpensePeriods {
    /// `today` is Brasília's date. When the period includes it, each comparison is cut to the
    /// same number of days, within its own range; the period itself is not cut.
    pub fn new(from: NaiveDate, to: NaiveDate, today: NaiveDate) -> Result<Self, DomainError> {
        if to < from {
            return Err(invalid("A data final não pode ser antes da inicial."));
        }
        if (to - from).num_days() + 1 > MAX_DAYS {
            return Err(invalid("Escolha um período de até um ano."));
        }
        let period = DateRange { from, to };
        let mut previous = previous_of(period).ok_or_else(out_of_range)?;
        let mut year_before = DateRange {
            from: year_earlier(from).ok_or_else(out_of_range)?,
            to: year_earlier(to).ok_or_else(out_of_range)?,
        };
        let compared_until = (from <= today && today <= to).then_some(today);
        if compared_until.is_some() {
            let elapsed = Days::new((today - from).num_days().unsigned_abs());
            previous = cut(previous, elapsed);
            year_before = cut(year_before, elapsed);
        }
        Ok(Self {
            period,
            previous,
            year_before,
            compared_until,
        })
    }

    pub fn period(&self) -> DateRange {
        self.period
    }

    pub fn previous(&self) -> DateRange {
        self.previous
    }

    pub fn year_before(&self) -> DateRange {
        self.year_before
    }

    pub fn compared_until(&self) -> Option<NaiveDate> {
        self.compared_until
    }

    /// Whether the period and both comparisons are whole months that ended.
    pub fn covers_whole_months(&self, today: NaiveDate) -> bool {
        [self.period, self.previous, self.year_before]
            .into_iter()
            .all(|range| {
                DatePeriod::new(Some(range.from), Some(range.to))
                    .is_ok_and(|period| period.covers_whole_months(today))
            })
    }
}

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "to",
        message: message.to_string(),
    }
}

fn out_of_range() -> DomainError {
    invalid("Data fora do intervalo aceito.")
}

fn cut(range: DateRange, elapsed: Days) -> DateRange {
    let to = range
        .from
        .checked_add_days(elapsed)
        .map_or(range.to, |to| to.min(range.to));
    DateRange {
        from: range.from,
        to,
    }
}

/// Chrono clamps the day to the month's last one, so 29 February maps to 28 February.
fn year_earlier(date: NaiveDate) -> Option<NaiveDate> {
    date.checked_sub_months(Months::new(12))
}

fn last_day_of_month(date: NaiveDate) -> Option<NaiveDate> {
    date.with_day(1)?
        .checked_add_months(Months::new(1))?
        .pred_opt()
}

/// The calendar unit (month, quarter, year) when `range` is exactly one, in months.
fn calendar_months(range: DateRange) -> Option<u32> {
    let DateRange { from, to } = range;
    if from.day() != 1 {
        return None;
    }
    [1, 3, 12].into_iter().find(|&months| {
        let aligned = match months {
            1 => true,
            3 => from.month0() % 3 == 0,
            _ => from.month() == 1,
        };
        aligned
            && from
                .checked_add_months(Months::new(months - 1))
                .and_then(last_day_of_month)
                == Some(to)
    })
}

fn previous_of(range: DateRange) -> Option<DateRange> {
    if let Some(months) = calendar_months(range) {
        let from = range.from.checked_sub_months(Months::new(months))?;
        let to = range.from.pred_opt()?;
        return Some(DateRange { from, to });
    }
    let length = Days::new(((range.to - range.from).num_days() + 1).unsigned_abs());
    Some(DateRange {
        from: range.from.checked_sub_days(length)?,
        to: range.from.pred_opt()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn covers_whole_months_only_when_both_comparisons_do_too() {
        let today = date("2029-06-15");
        let whole = |from: &str, to: &str| {
            ExpensePeriods::new(date(from), date(to), today)
                .unwrap()
                .covers_whole_months(today)
        };

        for (from, to) in [
            ("2029-03-01", "2029-03-31"),
            ("2029-01-01", "2029-03-31"),
            ("2028-01-01", "2028-12-31"),
        ] {
            assert!(whole(from, to), "{from} to {to}");
        }
        for (from, to) in [
            ("2029-03-05", "2029-03-05"),
            ("2029-04-01", "2029-05-31"),
            ("2029-02-01", "2029-02-28"),
            ("2029-06-01", "2029-06-30"),
        ] {
            assert!(!whole(from, to), "{from} to {to}");
        }
    }

    fn range(from: &str, to: &str) -> DateRange {
        DateRange {
            from: date(from),
            to: date(to),
        }
    }

    const PAST: &str = "2020-01-01";

    fn periods(from: &str, to: &str) -> ExpensePeriods {
        ExpensePeriods::new(date(from), date(to), date(PAST)).unwrap()
    }

    #[test]
    fn a_month_compares_with_the_previous_month_and_the_same_month_a_year_before() {
        let november = periods("2026-11-01", "2026-11-30");

        assert_eq!(november.previous(), range("2026-10-01", "2026-10-31"));
        assert_eq!(november.year_before(), range("2025-11-01", "2025-11-30"));
        assert_eq!(november.compared_until(), None);
        assert_eq!(
            periods("2026-03-01", "2026-03-31").previous(),
            range("2026-02-01", "2026-02-28")
        );
        assert_eq!(
            periods("2026-01-01", "2026-01-31").previous(),
            range("2025-12-01", "2025-12-31")
        );
    }

    #[test]
    fn a_quarter_compares_with_the_previous_quarter() {
        assert_eq!(
            periods("2026-10-01", "2026-12-31").previous(),
            range("2026-07-01", "2026-09-30")
        );
        assert_eq!(
            periods("2026-01-01", "2026-03-31").previous(),
            range("2025-10-01", "2025-12-31")
        );
        assert_eq!(
            periods("2026-02-01", "2026-04-30").previous(),
            range("2025-11-04", "2026-01-31"),
            "three months not on a quarter are dates of the same length"
        );
    }

    #[test]
    fn a_year_compares_with_the_previous_year_which_is_also_the_year_before() {
        let year = periods("2025-01-01", "2025-12-31");

        assert_eq!(year.previous(), range("2024-01-01", "2024-12-31"));
        assert_eq!(year.previous(), year.year_before());
    }

    #[test]
    fn other_dates_compare_with_the_same_number_of_days_ending_the_day_before() {
        let fortnight = periods("2026-03-10", "2026-03-24");

        assert_eq!(fortnight.previous(), range("2026-02-23", "2026-03-09"));
        assert_eq!(fortnight.year_before(), range("2025-03-10", "2025-03-24"));
        assert_eq!(
            periods("2026-03-10", "2026-03-10").previous(),
            range("2026-03-09", "2026-03-09")
        );
    }

    #[test]
    fn the_29th_of_february_maps_to_the_28th_a_year_before() {
        let leap = periods("2028-02-01", "2028-02-29");

        assert_eq!(leap.year_before(), range("2027-02-01", "2027-02-28"));
        assert_eq!(leap.previous(), range("2028-01-01", "2028-01-31"));
        assert_eq!(
            periods("2028-02-29", "2028-02-29").year_before(),
            range("2027-02-28", "2027-02-28")
        );
    }

    #[test]
    fn a_period_in_progress_cuts_each_comparison_to_the_same_days() {
        let november =
            ExpensePeriods::new(date("2026-11-01"), date("2026-11-30"), date("2026-11-07"))
                .unwrap();

        assert_eq!(november.period(), range("2026-11-01", "2026-11-30"));
        assert_eq!(november.compared_until(), Some(date("2026-11-07")));
        assert_eq!(november.previous(), range("2026-10-01", "2026-10-07"));
        assert_eq!(november.year_before(), range("2025-11-01", "2025-11-07"));
    }

    #[test]
    fn a_cut_comparison_stays_within_its_own_period() {
        let march = ExpensePeriods::new(date("2026-03-01"), date("2026-03-31"), date("2026-03-30"))
            .unwrap();
        assert_eq!(march.previous(), range("2026-02-01", "2026-02-28"));

        let leap = ExpensePeriods::new(date("2028-02-01"), date("2028-02-29"), date("2028-02-29"))
            .unwrap();
        assert_eq!(leap.previous(), range("2028-01-01", "2028-01-29"));
        assert_eq!(leap.year_before(), range("2027-02-01", "2027-02-28"));
    }

    #[test]
    fn the_first_and_last_days_count_as_in_progress_and_a_future_period_is_whole() {
        let first = ExpensePeriods::new(date("2026-11-01"), date("2026-11-30"), date("2026-11-01"))
            .unwrap();
        assert_eq!(first.previous(), range("2026-10-01", "2026-10-01"));

        let last = ExpensePeriods::new(date("2026-11-01"), date("2026-11-30"), date("2026-11-30"))
            .unwrap();
        assert_eq!(last.compared_until(), Some(date("2026-11-30")));
        assert_eq!(last.previous(), range("2026-10-01", "2026-10-30"));

        let future =
            ExpensePeriods::new(date("2026-12-01"), date("2026-12-31"), date("2026-11-30"))
                .unwrap();
        assert_eq!(future.compared_until(), None);
        assert_eq!(future.previous(), range("2026-11-01", "2026-11-30"));
    }

    #[test]
    fn up_to_366_days_and_an_end_after_the_start() {
        assert!(ExpensePeriods::new(date("2028-01-01"), date("2028-12-31"), date(PAST)).is_ok());
        assert!(ExpensePeriods::new(date("2026-01-01"), date("2027-01-01"), date(PAST)).is_ok());
        let refused =
            |from: &str, to: &str| match ExpensePeriods::new(date(from), date(to), date(PAST)) {
                Err(DomainError::Invalid { field, message }) => (field, message),
                other => panic!("{from}..{to} should be invalid, got {other:?}"),
            };
        assert_eq!(
            refused("2026-01-01", "2027-01-02"),
            ("to", "Escolha um período de até um ano.".to_string())
        );
        assert_eq!(
            refused("2026-03-02", "2026-03-01"),
            (
                "to",
                "A data final não pode ser antes da inicial.".to_string()
            )
        );
    }
}
