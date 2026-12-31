use chrono::{Datelike, Days, Months, NaiveDate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForecastGroup {
    Day,
    Week,
    Month,
}

text_enum!(ForecastGroup, "group", "Agrupamento inválido.", {
    Day => "day",
    Week => "week",
    Month => "month",
});

impl ForecastGroup {
    /// The first and the last day of the date's day, week (Monday to Sunday) or month.
    pub fn span(self, date: NaiveDate) -> (NaiveDate, NaiveDate) {
        match self {
            Self::Day => (date, date),
            Self::Week => {
                let monday = date - Days::new(date.weekday().num_days_from_monday().into());
                (monday, monday + Days::new(6))
            }
            Self::Month => {
                let first = date - Days::new(date.day0().into());
                (first, first + Months::new(1) - Days::new(1))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(ForecastGroup);

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn a_week_runs_from_monday_to_sunday_and_a_month_to_its_last_day() {
        use ForecastGroup::{Day, Month, Week};

        for (group, on, first, last) in [
            (Day, "2027-02-10", "2027-02-10", "2027-02-10"),
            (Week, "2027-01-01", "2026-12-28", "2027-01-03"),
            (Week, "2027-01-04", "2027-01-04", "2027-01-10"),
            (Month, "2027-02-10", "2027-02-01", "2027-02-28"),
            (Month, "2026-12-31", "2026-12-01", "2026-12-31"),
        ] {
            assert_eq!(group.span(date(on)), (date(first), date(last)), "{on}");
        }
    }
}
