use chrono::NaiveDate;
use uuid::Uuid;

use super::calendar::first_of_month;

/// ADR 0045 R2.1: a month a write touches. With an account, the write is checked against that
/// account's closed horizon; without one, against the company's month close.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PeriodTouch {
    pub company_id: Uuid,
    pub month: NaiveDate,
    pub account_id: Option<Uuid>,
}

impl PeriodTouch {
    pub fn account(company_id: Uuid, account_id: Uuid, date: NaiveDate) -> Self {
        Self {
            company_id,
            month: first_of_month(date),
            account_id: Some(account_id),
        }
    }

    pub fn key(&self) -> (Uuid, NaiveDate) {
        (self.company_id, self.month)
    }
}

/// A locked (account, month): the account is closed up to a month at or after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosedPeriod {
    pub account_id: Uuid,
    pub month: NaiveDate,
}

/// ADR 0045 R2.1 and Q-31: an account whose last live closed month is `last_closed` is locked for
/// every date up to that month's last day, the months before its first month to close included.
pub fn under_horizon(last_closed: NaiveDate, date: NaiveDate) -> bool {
    first_of_month(date) <= first_of_month(last_closed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn an_account_touch_keeps_the_first_day_of_the_month() {
        let company_id = Uuid::now_v7();
        let account_id = Uuid::now_v7();

        let touch = PeriodTouch::account(company_id, account_id, date("2026-10-31"));

        assert_eq!(touch.month, date("2026-10-01"));
        assert_eq!(touch.account_id, Some(account_id));
        assert_eq!(touch.key(), (company_id, date("2026-10-01")));
    }

    #[test]
    fn every_day_of_the_last_closed_month_is_locked() {
        assert!(under_horizon(date("2026-10-01"), date("2026-10-01")));
        assert!(under_horizon(date("2026-10-01"), date("2026-10-31")));
    }

    #[test]
    fn the_months_before_the_last_closed_month_are_locked() {
        assert!(under_horizon(date("2026-10-01"), date("2026-08-15")));
        assert!(under_horizon(date("2026-10-01"), date("2025-12-31")));
    }

    #[test]
    fn the_month_after_the_last_closed_month_is_free() {
        assert!(!under_horizon(date("2026-10-01"), date("2026-11-01")));
        assert!(!under_horizon(date("2026-12-01"), date("2027-01-01")));
    }
}
