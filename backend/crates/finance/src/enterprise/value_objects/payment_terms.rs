use chrono::{Datelike, Duration, NaiveDate, Weekday};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaymentTerms {
    pub buyer_days: i32,
    pub producer_days: i32,
    pub buyer_pays_on: NaiveDate,
    pub producer_paid_on: NaiveDate,
    pub slack_days: i32,
    pub risk: bool,
}

const FIXED_HOLIDAYS: [(u32, u32); 9] = [
    (1, 1),
    (4, 21),
    (5, 1),
    (9, 7),
    (10, 12),
    (11, 2),
    (11, 15),
    (11, 20),
    (12, 25),
];

const EASTER_OFFSETS: [i64; 4] = [-48, -47, -2, 60];

pub fn easter_sunday(year: i32) -> NaiveDate {
    let a = year % 19;
    let b = year / 100;
    let c = year % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(year, month as u32, day as u32).unwrap_or_default()
}

pub fn is_national_holiday(date: NaiveDate) -> bool {
    FIXED_HOLIDAYS.contains(&(date.month(), date.day()))
        || EASTER_OFFSETS
            .iter()
            .any(|&offset| easter_sunday(date.year()) + Duration::days(offset) == date)
}

pub fn add_business_days(date: NaiveDate, days: i32) -> NaiveDate {
    let mut current = date;
    let mut left = days;
    while left > 0 {
        let Some(next) = current.succ_opt() else {
            break;
        };
        current = next;
        if !matches!(current.weekday(), Weekday::Sat | Weekday::Sun)
            && !is_national_holiday(current)
        {
            left -= 1;
        }
    }
    current
}

impl PaymentTerms {
    pub fn new(today: NaiveDate, buyer_days: i32, producer_days: i32) -> Self {
        let slack_days = producer_days - buyer_days;
        Self {
            buyer_days,
            producer_days,
            buyer_pays_on: add_business_days(today, buyer_days),
            producer_paid_on: add_business_days(today, producer_days),
            slack_days,
            risk: slack_days < 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn counts_business_days_from_the_day_after_skipping_the_weekend() {
        let friday = date("2026-10-16");

        assert_eq!(add_business_days(friday, 0), friday);
        assert_eq!(add_business_days(friday, 1), date("2026-10-19"));
        assert_eq!(add_business_days(friday, 2), date("2026-10-20"));
        assert_eq!(add_business_days(friday, 3), date("2026-10-21"));
        assert_eq!(add_business_days(date("2026-10-17"), 1), date("2026-10-19"));
    }

    #[test]
    fn computes_easter_sunday_for_several_years() {
        for (year, easter) in [
            (2000, "2000-04-23"),
            (2019, "2019-04-21"),
            (2024, "2024-03-31"),
            (2025, "2025-04-20"),
            (2026, "2026-04-05"),
            (2027, "2027-03-28"),
            (2028, "2028-04-16"),
            (2038, "2038-04-25"),
            (2285, "2285-03-22"),
        ] {
            assert_eq!(easter_sunday(year), date(easter), "{year}");
        }
    }

    #[test]
    fn the_national_holidays_include_the_fixed_and_the_movable_ones() {
        for holiday in [
            "2026-01-01",
            "2026-04-21",
            "2026-05-01",
            "2026-09-07",
            "2026-10-12",
            "2026-11-02",
            "2026-11-15",
            "2026-11-20",
            "2026-12-25",
            "2026-02-16",
            "2026-02-17",
            "2026-04-03",
            "2026-06-04",
            "2027-02-08",
            "2027-02-09",
            "2027-03-26",
            "2027-05-27",
        ] {
            assert!(is_national_holiday(date(holiday)), "{holiday}");
        }
        for business_day in ["2026-02-18", "2027-02-10", "2026-04-06", "2026-10-16"] {
            assert!(!is_national_holiday(date(business_day)), "{business_day}");
        }
    }

    #[test]
    fn business_days_skip_the_national_holidays() {
        assert_eq!(add_business_days(date("2026-10-30"), 2), date("2026-11-04"));
        assert_eq!(add_business_days(date("2027-02-05"), 1), date("2027-02-10"));
        assert_eq!(add_business_days(date("2026-04-02"), 1), date("2026-04-06"));
        assert_eq!(add_business_days(date("2026-12-24"), 1), date("2026-12-28"));
    }

    #[test]
    fn the_slack_is_the_producer_term_minus_the_buyer_term_and_negative_is_a_risk() {
        let friday = date("2026-10-16");

        let safe = PaymentTerms::new(friday, 2, 3);
        let risky = PaymentTerms::new(friday, 3, 2);
        let even = PaymentTerms::new(friday, 2, 2);

        assert_eq!(safe.buyer_pays_on, date("2026-10-20"));
        assert_eq!(safe.producer_paid_on, date("2026-10-21"));
        assert_eq!((safe.slack_days, safe.risk), (1, false));
        assert_eq!((risky.slack_days, risky.risk), (-1, true));
        assert_eq!((even.slack_days, even.risk), (0, false));
    }
}
