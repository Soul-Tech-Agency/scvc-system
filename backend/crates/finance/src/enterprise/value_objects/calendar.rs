use chrono::{DateTime, Datelike, Duration, Months, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::DomainError;

pub fn today() -> NaiveDate {
    date_of(Utc::now())
}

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
    start_of(date + Duration::days(1)) - Duration::microseconds(1)
}

pub const AFTER_TODAY: &str = "A data não pode ser depois de hoje.";

/// The day money moved: today in Brasília at the latest.
pub fn check_not_future(date: NaiveDate, field: &'static str) -> Result<(), DomainError> {
    if date > today() {
        return Err(DomainError::Invalid {
            field,
            message: AFTER_TODAY.to_string(),
        });
    }
    Ok(())
}

pub fn format_date(date: NaiveDate) -> String {
    date.format("%d/%m/%Y").to_string()
}

pub fn format_time(moment: DateTime<Utc>) -> String {
    moment.with_timezone(&Sao_Paulo).format("%H:%M").to_string()
}

pub fn first_of_month(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap_or(date)
}

pub fn add_months(month: NaiveDate, months: u32) -> NaiveDate {
    month
        .checked_add_months(Months::new(months))
        .unwrap_or(month)
}

pub fn format_month(date: NaiveDate) -> String {
    date.format("%m/%Y").to_string()
}

pub fn parse_month(field: &'static str, text: &str) -> Result<NaiveDate, DomainError> {
    let invalid = || DomainError::Invalid {
        field,
        message: "Informe o mês no formato aaaa-mm.".to_string(),
    };
    if text.len() != 7 {
        return Err(invalid());
    }
    NaiveDate::parse_from_str(&format!("{text}-01"), "%Y-%m-%d").map_err(|_| invalid())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn a_month_is_read_as_its_first_day() {
        assert_eq!(parse_month("month", "2026-09").unwrap(), date("2026-09-01"));
        for text in ["2026-9", "2026-13", "09/2026", "2026-09-01", ""] {
            assert!(
                matches!(
                    parse_month("month", text),
                    Err(DomainError::Invalid { field: "month", .. })
                ),
                "{text}"
            );
        }
    }

    #[test]
    fn a_day_starts_at_midnight_in_brasilia() {
        assert_eq!(
            start_of(date("2026-03-10")),
            "2026-03-10T03:00:00Z".parse::<DateTime<Utc>>().unwrap()
        );
        assert_eq!(
            end_of(date("2026-03-10")),
            "2026-03-11T02:59:59.999999Z"
                .parse::<DateTime<Utc>>()
                .unwrap()
        );
    }

    #[test]
    fn ten_at_night_in_brasilia_is_still_that_day() {
        let moment = "2026-03-11T01:00:00Z".parse::<DateTime<Utc>>().unwrap();

        assert_eq!(date_of(moment), date("2026-03-10"));
    }

    #[test]
    fn a_day_without_midnight_starts_at_the_first_hour() {
        assert_eq!(
            start_of(date("2018-11-04")),
            "2018-11-04T03:00:00Z".parse::<DateTime<Utc>>().unwrap()
        );
    }

    #[test]
    fn dates_are_written_day_month_year() {
        assert_eq!(format_date(date("2026-03-09")), "09/03/2026");
    }

    #[test]
    fn a_month_starts_on_its_first_day_and_is_written_month_year() {
        assert_eq!(first_of_month(date("2026-03-25")), date("2026-03-01"));
        assert_eq!(format_month(date("2026-03-01")), "03/2026");
    }
}
