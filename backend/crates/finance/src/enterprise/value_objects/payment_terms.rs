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

pub fn add_business_days(date: NaiveDate, days: i32) -> NaiveDate {
    let mut current = date;
    let mut left = days;
    while left > 0 {
        current += Duration::days(1);
        if !matches!(current.weekday(), Weekday::Sat | Weekday::Sun) {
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
