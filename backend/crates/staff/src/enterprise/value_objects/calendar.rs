use chrono::{DateTime, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::America::Sao_Paulo;

pub fn date_of(moment: DateTime<Utc>) -> NaiveDate {
    moment.with_timezone(&Sao_Paulo).date_naive()
}

pub fn start_of(date: NaiveDate) -> DateTime<Utc> {
    let midnight = date.and_time(NaiveTime::MIN);
    Sao_Paulo
        .from_local_datetime(&midnight)
        .earliest()
        .or_else(|| {
            Sao_Paulo
                .from_local_datetime(&(midnight + Duration::hours(1)))
                .earliest()
        })
        .map(|moment| moment.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&(midnight + Duration::hours(3))))
}

pub fn end_of(date: NaiveDate) -> DateTime<Utc> {
    start_of(date + Duration::days(1))
}

pub fn to_the_minute(moment: DateTime<Utc>) -> DateTime<Utc> {
    let seconds = moment.timestamp();
    DateTime::from_timestamp(seconds - seconds.rem_euclid(60), 0).unwrap_or(moment)
}

pub fn to_the_second(moment: DateTime<Utc>) -> DateTime<Utc> {
    DateTime::from_timestamp(moment.timestamp(), 0).unwrap_or(moment)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moment(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    #[test]
    fn the_date_is_brasilias() {
        assert_eq!(
            date_of(moment("2026-10-17T01:30:00Z")),
            NaiveDate::from_ymd_opt(2026, 10, 16).unwrap()
        );
    }

    #[test]
    fn a_day_starts_at_brasilias_midnight() {
        let day = NaiveDate::from_ymd_opt(2026, 10, 16).unwrap();

        assert_eq!(start_of(day), moment("2026-10-16T03:00:00Z"));
        assert_eq!(end_of(day), moment("2026-10-17T03:00:00Z"));
    }

    #[test]
    fn truncates_to_the_minute_and_to_the_second() {
        let at = moment("2026-10-16T10:58:59.900Z");

        assert_eq!(to_the_minute(at), moment("2026-10-16T10:58:00Z"));
        assert_eq!(to_the_second(at), moment("2026-10-16T10:58:59Z"));
    }
}
