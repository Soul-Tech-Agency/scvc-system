use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;

pub fn date_of(moment: DateTime<Utc>) -> NaiveDate {
    moment.with_timezone(&Sao_Paulo).date_naive()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_date_is_the_one_in_brasilia() {
        let moment = DateTime::parse_from_rfc3339("2027-01-01T02:00:00Z")
            .unwrap()
            .with_timezone(&Utc);

        assert_eq!(
            date_of(moment),
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
        );
    }
}
