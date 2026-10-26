use chrono::{DateTime, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftPeriod {
    Day,
    Night,
}

fn brasilia(date: NaiveDate, hour: u32) -> DateTime<Utc> {
    let local = date.and_time(NaiveTime::from_hms_opt(hour, 0, 0).unwrap_or(NaiveTime::MIN));
    Sao_Paulo
        .from_local_datetime(&local)
        .earliest()
        .map_or_else(
            || Utc.from_utc_datetime(&(local + Duration::hours(3))),
            |time| time.with_timezone(&Utc),
        )
}

impl ShiftPeriod {
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "day" => Ok(Self::Day),
            "night" => Ok(Self::Night),
            _ => Err(DomainError::Invalid {
                field: "period",
                message: "Escolha o turno: dia ou noite.".to_string(),
            }),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Night => "night",
        }
    }

    pub fn starts_at(self, date: NaiveDate) -> DateTime<Utc> {
        match self {
            Self::Day => brasilia(date, 7),
            Self::Night => brasilia(date, 19),
        }
    }

    pub fn ends_at(self, date: NaiveDate) -> DateTime<Utc> {
        match self {
            Self::Day => brasilia(date, 19),
            Self::Night => brasilia(date + Duration::days(1), 7),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    #[test]
    fn the_day_shift_runs_from_seven_to_nineteen_in_brasilia() {
        let date = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap();

        assert_eq!(
            ShiftPeriod::Day.starts_at(date),
            at("2026-03-15T07:00:00-03:00")
        );
        assert_eq!(
            ShiftPeriod::Day.ends_at(date),
            at("2026-03-15T19:00:00-03:00")
        );
    }

    #[test]
    fn the_night_shift_ends_at_seven_of_the_next_day() {
        let date = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap();

        assert_eq!(
            ShiftPeriod::Night.starts_at(date),
            at("2026-03-15T19:00:00-03:00")
        );
        assert_eq!(
            ShiftPeriod::Night.ends_at(date),
            at("2026-03-16T07:00:00-03:00")
        );
    }

    #[test]
    fn parses_day_and_night_only() {
        assert_eq!(ShiftPeriod::parse("night").unwrap(), ShiftPeriod::Night);
        assert_eq!(ShiftPeriod::Day.as_str(), "day");
        assert!(matches!(
            ShiftPeriod::parse("dia"),
            Err(DomainError::Invalid {
                field: "period",
                ..
            })
        ));
    }
}
