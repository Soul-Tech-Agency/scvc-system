use chrono::{DateTime, Duration, FixedOffset, NaiveDate, TimeZone, Utc};
use chrono_tz::America::Sao_Paulo;

pub(crate) fn date_of(at: DateTime<Utc>) -> NaiveDate {
    at.with_timezone(&Sao_Paulo).date_naive()
}

pub(crate) fn local(at: DateTime<Utc>) -> DateTime<FixedOffset> {
    at.with_timezone(&Sao_Paulo).fixed_offset()
}

pub(crate) fn today() -> NaiveDate {
    date_of(Utc::now())
}

pub(crate) fn start_of(date: NaiveDate) -> DateTime<Utc> {
    let midnight = date.and_hms_opt(0, 0, 0).unwrap_or_default();
    Sao_Paulo
        .from_local_datetime(&midnight)
        .earliest()
        .map(|at| at.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&midnight) + Duration::hours(3))
}

pub(crate) fn end_of(date: NaiveDate) -> DateTime<Utc> {
    match date.succ_opt() {
        Some(next) => start_of(next),
        None => start_of(date) + Duration::days(1),
    }
}

pub(crate) fn format(date: NaiveDate) -> String {
    date.format("%d/%m/%Y").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(value: &str) -> NaiveDate {
        NaiveDate::parse_from_str(value, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn a_late_evening_in_brasilia_is_still_that_day() {
        let at = Utc.with_ymd_and_hms(2026, 3, 11, 1, 30, 0).unwrap();
        assert_eq!(date_of(at), date("2026-03-10"));
    }

    #[test]
    fn a_day_starts_at_three_in_utc() {
        assert_eq!(
            start_of(date("2026-03-10")),
            Utc.with_ymd_and_hms(2026, 3, 10, 3, 0, 0).unwrap()
        );
        assert_eq!(
            end_of(date("2026-03-10")),
            Utc.with_ymd_and_hms(2026, 3, 11, 3, 0, 0).unwrap()
        );
    }

    #[test]
    fn a_time_is_shown_with_the_brasilia_offset() {
        let at = Utc.with_ymd_and_hms(2026, 11, 23, 17, 5, 12).unwrap();
        assert_eq!(local(at).to_rfc3339(), "2026-11-23T14:05:12-03:00");
    }

    #[test]
    fn formats_as_day_month_year() {
        assert_eq!(format(date("2026-03-09")), "09/03/2026");
    }
}
