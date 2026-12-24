use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;

pub fn brasilia_date(at: DateTime<Utc>) -> NaiveDate {
    at.with_timezone(&Sao_Paulo).date_naive()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_22_30_in_brasilia_it_is_still_the_same_day_though_utc_is_the_next() {
        let at = DateTime::parse_from_rfc3339("2026-11-27T01:30:00Z")
            .unwrap()
            .to_utc();

        assert_eq!(
            brasilia_date(at),
            NaiveDate::from_ymd_opt(2026, 11, 26).unwrap()
        );
    }
}
