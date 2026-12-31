use chrono::{Datelike, Duration, NaiveDate};
use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Month(NaiveDate);

fn invalid() -> DomainError {
    DomainError::Invalid {
        field: "month",
        message: "Informe o mês no formato aaaa-mm.".to_string(),
    }
}

impl Month {
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        let (year, month) = text.split_once('-').ok_or_else(invalid)?;
        let digits = |part: &str, length: usize| {
            part.len() == length && part.chars().all(|character| character.is_ascii_digit())
        };
        if !digits(year, 4) || !digits(month, 2) {
            return Err(invalid());
        }
        let year: i32 = year.parse().map_err(|_| invalid())?;
        let month: u32 = month.parse().map_err(|_| invalid())?;
        NaiveDate::from_ymd_opt(year, month, 1)
            .map(Self)
            .ok_or_else(invalid)
    }

    pub fn of(date: NaiveDate) -> Self {
        Self(date.with_day(1).unwrap_or(date))
    }

    pub fn restore(first_day: NaiveDate) -> Result<Self, DomainError> {
        if first_day.day() == 1 {
            Ok(Self(first_day))
        } else {
            Err(invalid())
        }
    }

    pub fn first_day(self) -> NaiveDate {
        self.0
    }

    pub fn next(self) -> Self {
        let (year, month) = if self.0.month() == 12 {
            (self.0.year() + 1, 1)
        } else {
            (self.0.year(), self.0.month() + 1)
        };
        Self(NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(self.0))
    }

    pub fn previous(self) -> Self {
        Self::of(self.0 - Duration::days(1))
    }

    pub fn last_day(self) -> NaiveDate {
        self.next().0 - Duration::days(1)
    }

    #[cfg(test)]
    pub fn contains(self, date: NaiveDate) -> bool {
        Self::of(date) == self
    }

    pub fn has_ended(self, today: NaiveDate) -> bool {
        today > self.last_day()
    }

    pub fn days(self) -> impl Iterator<Item = NaiveDate> {
        let last = self.last_day();
        self.0.iter_days().take_while(move |day| *day <= last)
    }

    pub fn label(self) -> String {
        self.0.format("%Y-%m").to_string()
    }
}

/// As a message names them, oldest first: "10/2026, 11/2026 e 12/2026".
pub fn months_text(months: &[Month]) -> String {
    let mut months = months.to_vec();
    months.sort();
    let names: Vec<String> = months
        .iter()
        .map(|month| month.0.format("%m/%Y").to_string())
        .collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} e {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn parses_year_and_month() {
        let month = Month::parse("2026-10").unwrap();

        assert_eq!(month.first_day(), date(2026, 10, 1));
        assert_eq!(month.last_day(), date(2026, 10, 31));
        assert_eq!(month.label(), "2026-10");
        assert_eq!(month.days().count(), 31);
    }

    #[test]
    fn a_message_names_every_month_from_the_oldest() {
        let months = ["2027-01", "2026-11", "2026-12"].map(|month| Month::parse(month).unwrap());

        assert_eq!(months_text(&months), "11/2026, 12/2026 e 01/2027");
        assert_eq!(months_text(&months[..2]), "11/2026 e 01/2027");
        assert_eq!(months_text(&months[..1]), "01/2027");
    }

    #[test]
    fn rejects_anything_but_yyyy_mm() {
        for text in [
            "2026-13",
            "2026-1",
            "26-10",
            "2026/10",
            "2026-10-01",
            "abcd-ef",
        ] {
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
    fn december_is_followed_by_january() {
        assert_eq!(
            Month::parse("2026-12").unwrap().next(),
            Month::parse("2027-01").unwrap()
        );
        assert_eq!(
            Month::parse("2028-02").unwrap().last_day(),
            date(2028, 2, 29)
        );
    }

    #[test]
    fn january_is_preceded_by_december() {
        assert_eq!(
            Month::parse("2027-01").unwrap().previous(),
            Month::parse("2026-12").unwrap()
        );
        assert_eq!(
            Month::parse("2026-11").unwrap().previous(),
            Month::parse("2026-10").unwrap()
        );
    }

    #[test]
    fn a_month_ends_after_its_last_day() {
        let october = Month::parse("2026-10").unwrap();

        assert!(!october.has_ended(date(2026, 10, 31)));
        assert!(october.has_ended(date(2026, 11, 1)));
        assert!(october.contains(date(2026, 10, 31)));
        assert!(!october.contains(date(2026, 11, 1)));
    }

    #[test]
    fn restores_only_a_first_day() {
        assert!(Month::restore(date(2026, 10, 1)).is_ok());
        assert!(Month::restore(date(2026, 10, 2)).is_err());
    }

    #[test]
    fn rejects_a_sign_in_the_year_or_the_month() {
        for text in ["2026-+1", "+026-10", "-001-10"] {
            assert!(Month::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn counts_the_days_of_each_month_and_knows_a_month_ends_after_its_last_day() {
        assert_eq!(Month::parse("2027-02").unwrap().days().count(), 28);
        assert_eq!(Month::parse("2028-02").unwrap().days().count(), 29);
        assert_eq!(Month::parse("2026-04").unwrap().days().count(), 30);
        assert_eq!(
            Month::parse("2026-12").unwrap().last_day(),
            date(2026, 12, 31)
        );
        assert!(Month::parse("2026-12").unwrap().has_ended(date(2027, 1, 1)));
    }
}
