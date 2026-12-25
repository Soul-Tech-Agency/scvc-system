use chrono::{DateTime, Days, NaiveDate, NaiveTime, TimeDelta, TimeZone, Utc};
use chrono_tz::America::Sao_Paulo;

pub fn brasilia_date(at: DateTime<Utc>) -> NaiveDate {
    at.with_timezone(&Sao_Paulo).date_naive()
}

pub fn today() -> NaiveDate {
    brasilia_date(Utc::now())
}

/// The last microsecond of the day in Brasília.
pub fn end_of_day(day: NaiveDate) -> Option<DateTime<Utc>> {
    let next = day.checked_add_days(Days::new(1))?.and_time(NaiveTime::MIN);
    let midnight = Sao_Paulo.from_local_datetime(&next).earliest()?;
    Some(midnight.to_utc() - TimeDelta::microseconds(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_ends_at_its_last_microsecond_in_brasilia() {
        let day = NaiveDate::from_ymd_opt(2026, 10, 17).unwrap();

        assert_eq!(end_of_day(day), Some(at("2026-10-18T02:59:59.999999Z")));
        assert_eq!(brasilia_date(end_of_day(day).unwrap()), day);
    }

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
