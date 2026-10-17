use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;

pub fn brasilia_date(at: DateTime<Utc>) -> NaiveDate {
    at.with_timezone(&Sao_Paulo).date_naive()
}

pub fn today() -> NaiveDate {
    brasilia_date(Utc::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text).unwrap().to_utc()
    }

    #[test]
    fn at_22_30_in_brasilia_it_is_still_the_same_day_though_utc_is_the_next() {
        assert_eq!(
            brasilia_date(at("2026-10-18T01:30:00Z")),
            NaiveDate::from_ymd_opt(2026, 10, 17).unwrap()
        );
    }

    #[test]
    fn midnight_in_brasilia_is_the_next_day() {
        assert_eq!(
            brasilia_date(at("2026-10-18T03:00:00Z")),
            NaiveDate::from_ymd_opt(2026, 10, 18).unwrap()
        );
    }
}
