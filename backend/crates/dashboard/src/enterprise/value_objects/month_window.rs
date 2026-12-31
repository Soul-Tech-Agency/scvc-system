use chrono::{DateTime, Datelike, Months as CalendarMonths, NaiveDate, Utc};

use super::brasilia::brasilia_start;
use super::ready_chart::{ChartPeriod, Months};

/// Whole months, from the first day of one up to the first day of another, not included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MonthWindow {
    pub from: NaiveDate,
    pub until: NaiveDate,
}

pub fn month_of(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap_or(date)
}

fn later(month: NaiveDate, count: u32) -> NaiveDate {
    month
        .checked_add_months(CalendarMonths::new(count))
        .unwrap_or(NaiveDate::MAX)
}

fn earlier(month: NaiveDate, count: u32) -> NaiveDate {
    month
        .checked_sub_months(CalendarMonths::new(count))
        .unwrap_or(NaiveDate::MIN)
}

impl MonthWindow {
    /// The month of `today` and the ones before it.
    pub fn ending(today: NaiveDate, months: Months) -> Self {
        let until = later(month_of(today), 1);
        Self {
            from: earlier(until, months.count()),
            until,
        }
    }

    /// The month of `today` and the ones after it.
    pub fn starting(today: NaiveDate, months: Months) -> Self {
        let from = month_of(today);
        Self {
            from,
            until: later(from, months.count()),
        }
    }

    pub fn of(today: NaiveDate, period: ChartPeriod) -> Self {
        let month = month_of(today);
        match period {
            ChartPeriod::ThisMonth => Self {
                from: month,
                until: later(month, 1),
            },
            ChartPeriod::LastMonth => Self {
                from: earlier(month, 1),
                until: month,
            },
            ChartPeriod::ThisYear => {
                let from = month.with_month(1).unwrap_or(month);
                Self {
                    from,
                    until: later(from, 12),
                }
            }
            ChartPeriod::LastYear => {
                let until = month.with_month(1).unwrap_or(month);
                Self {
                    from: earlier(until, 12),
                    until,
                }
            }
        }
    }

    pub fn months(self) -> impl Iterator<Item = NaiveDate> + Clone {
        (0..)
            .map(move |count| later(self.from, count))
            .take_while(move |month| *month < self.until)
    }

    /// The instant where each month ends in Brasília: the first one that is already of the next.
    pub fn ends(self) -> Vec<DateTime<Utc>> {
        self.months()
            .map(|month| brasilia_start(later(month, 1)))
            .collect()
    }

    pub fn last_day(self) -> NaiveDate {
        self.until.pred_opt().unwrap_or(self.until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn a_window_ends_with_the_current_month_and_crosses_the_year() {
        let window = MonthWindow::ending(day(2027, 2, 28), Months::Six);

        assert_eq!(window.from, day(2026, 9, 1));
        assert_eq!(window.until, day(2027, 3, 1));
        let months: Vec<NaiveDate> = window.months().collect();
        assert_eq!(months.len(), 6);
        assert_eq!(months[4], day(2027, 1, 1));
        let year = MonthWindow::ending(day(2026, 12, 31), Months::Twelve);
        assert_eq!((year.from, year.until), (day(2026, 1, 1), day(2027, 1, 1)));
    }

    #[test]
    fn a_due_window_is_the_current_month_and_the_next_five() {
        let window = MonthWindow::starting(day(2026, 11, 26), Months::Six);

        assert_eq!(
            (window.from, window.until),
            (day(2026, 11, 1), day(2027, 5, 1))
        );
    }

    #[test]
    fn a_period_is_whole_months() {
        let today = day(2027, 1, 31);

        for (period, from, to) in [
            (ChartPeriod::ThisMonth, day(2027, 1, 1), day(2027, 1, 31)),
            (ChartPeriod::LastMonth, day(2026, 12, 1), day(2026, 12, 31)),
            (ChartPeriod::ThisYear, day(2027, 1, 1), day(2027, 12, 31)),
            (ChartPeriod::LastYear, day(2026, 1, 1), day(2026, 12, 31)),
        ] {
            let window = MonthWindow::of(today, period);
            assert_eq!((window.from, window.last_day()), (from, to), "{period:?}");
        }
        let leap = MonthWindow::of(day(2028, 3, 1), ChartPeriod::LastMonth);
        assert_eq!(leap.last_day(), day(2028, 2, 29));
    }

    #[test]
    fn last_year_is_the_whole_one_before_from_its_first_day_to_its_last() {
        for (today, year) in [
            (day(2026, 12, 31), 2025),
            (day(2027, 1, 1), 2026),
            (day(2027, 12, 31), 2026),
            (day(2028, 2, 29), 2027),
        ] {
            let window = MonthWindow::of(today, ChartPeriod::LastYear);
            assert_eq!(
                (window.from, window.last_day()),
                (day(year, 1, 1), day(year, 12, 31)),
                "{today}"
            );
            assert_eq!(window.months().count(), 12);
        }
    }

    #[test]
    fn each_month_ends_at_midnight_in_brasilia_also_at_the_turn_of_the_year() {
        let ends = MonthWindow::ending(day(2027, 2, 10), Months::Six).ends();

        let ends: Vec<String> = ends.iter().map(DateTime::to_rfc3339).collect();
        assert_eq!(ends.len(), 6);
        assert_eq!(ends[3], "2027-01-01T03:00:00+00:00");
        assert_eq!(ends[5], "2027-03-01T03:00:00+00:00");
    }
}
