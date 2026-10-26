use chrono::{Datelike, Months, NaiveDate};
use shared_kernel::DomainError;

const MONTH_FORMAT: &str = "Informe o mês no formato AAAA-MM.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Month {
    first_day: NaiveDate,
}

fn invalid() -> DomainError {
    DomainError::Invalid {
        field: "month",
        message: MONTH_FORMAT.to_string(),
    }
}

impl Month {
    pub fn of(day: NaiveDate) -> Self {
        Self {
            first_day: day.with_day(1).unwrap_or(day),
        }
    }

    pub fn parse(text: &str) -> Result<Self, DomainError> {
        let (year, month) = text.split_once('-').ok_or_else(invalid)?;
        let digits = |part: &str, length: usize| {
            part.len() == length && part.bytes().all(|byte| byte.is_ascii_digit())
        };
        if !digits(year, 4) || !digits(month, 2) {
            return Err(invalid());
        }
        let year: i32 = year.parse().map_err(|_| invalid())?;
        let month: u32 = month.parse().map_err(|_| invalid())?;
        NaiveDate::from_ymd_opt(year, month, 1)
            .map(|first_day| Self { first_day })
            .ok_or_else(invalid)
    }

    pub fn first_day(&self) -> NaiveDate {
        self.first_day
    }

    pub fn next_first_day(&self) -> NaiveDate {
        self.first_day
            .checked_add_months(Months::new(1))
            .unwrap_or(NaiveDate::MAX)
    }

    pub fn contains(&self, day: NaiveDate) -> bool {
        day >= self.first_day && day < self.next_first_day()
    }

    pub fn text(&self) -> String {
        self.first_day.format("%Y-%m").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(month: u32, value: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, month, value).unwrap()
    }

    #[test]
    fn parses_a_year_and_a_month() {
        let october = Month::parse("2026-10").unwrap();

        assert_eq!(october.first_day(), day(10, 1));
        assert_eq!(october.next_first_day(), day(11, 1));
        assert_eq!(october.text(), "2026-10");
    }

    #[test]
    fn rejects_anything_else_on_the_month_field() {
        for text in ["2026-13", "2026-1", "26-10", "outubro", "2026-10-01", ""] {
            assert!(
                matches!(
                    Month::parse(text),
                    Err(DomainError::Invalid { field: "month", ref message }) if message == MONTH_FORMAT
                ),
                "{text}"
            );
        }
    }

    #[test]
    fn contains_only_its_own_days() {
        let october = Month::of(day(10, 17));

        assert!(october.contains(day(10, 1)));
        assert!(october.contains(day(10, 31)));
        assert!(!october.contains(day(9, 30)));
        assert!(!october.contains(day(11, 1)));
    }

    #[test]
    fn rejects_a_sign_inside_the_year_or_the_month() {
        for text in ["+026-10", "2026-+1", "-026-10", " 2026-10", "2026-10 "] {
            assert!(
                matches!(
                    Month::parse(text),
                    Err(DomainError::Invalid { field: "month", .. })
                ),
                "{text}"
            );
        }
    }

    #[test]
    fn december_ends_in_january() {
        assert_eq!(
            Month::parse("2026-12").unwrap().next_first_day(),
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()
        );
    }
}
