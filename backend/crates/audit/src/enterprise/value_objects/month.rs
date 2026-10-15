use chrono::{DateTime, Datelike, TimeZone, Utc};
use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Month {
    year: i32,
    month: u32,
}

impl Month {
    pub fn of(at: DateTime<Utc>) -> Self {
        Self {
            year: at.year(),
            month: at.month(),
        }
    }

    pub fn year(&self) -> i32 {
        self.year
    }

    pub fn month(&self) -> u32 {
        self.month
    }

    pub fn next(&self) -> Self {
        if self.month == 12 {
            Self {
                year: self.year + 1,
                month: 1,
            }
        } else {
            Self {
                year: self.year,
                month: self.month + 1,
            }
        }
    }

    pub fn and_following(&self, count: usize) -> Vec<Month> {
        std::iter::successors(Some(*self), |month| Some(month.next()))
            .take(count + 1)
            .collect()
    }

    pub fn start(&self) -> Result<DateTime<Utc>, DomainError> {
        Utc.with_ymd_and_hms(self.year, self.month, 1, 0, 0, 0)
            .single()
            .ok_or_else(|| DomainError::Invalid {
                field: "month",
                message: "Mês inválido.".to_string(),
            })
    }

    pub fn end(&self) -> Result<DateTime<Utc>, DomainError> {
        self.next().start()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    #[test]
    fn is_the_utc_month_of_a_time() {
        let month = Month::of(at("2026-10-31T23:30:00-03:00"));

        assert_eq!((month.year(), month.month()), (2026, 11));
    }

    #[test]
    fn starts_on_the_first_day_and_ends_where_the_next_one_starts() {
        let month = Month::of(at("2026-10-15T12:00:00Z"));

        assert_eq!(month.start().unwrap(), at("2026-10-01T00:00:00Z"));
        assert_eq!(month.end().unwrap(), at("2026-11-01T00:00:00Z"));
    }

    #[test]
    fn december_is_followed_by_january_of_the_next_year() {
        let months = Month::of(at("2026-11-20T00:00:00Z")).and_following(2);
        let labels: Vec<(i32, u32)> = months
            .iter()
            .map(|month| (month.year(), month.month()))
            .collect();

        assert_eq!(labels, [(2026, 11), (2026, 12), (2027, 1)]);
        assert_eq!(months[1].end().unwrap(), at("2027-01-01T00:00:00Z"));
    }
}
