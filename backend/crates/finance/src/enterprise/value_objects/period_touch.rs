use chrono::NaiveDate;
use uuid::Uuid;

use super::calendar::first_of_month;
use crate::enterprise::statement::month_close::STOCK_LOCK_ACTIVE;

/// Which closes refuse a touch, under its month's key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PeriodCheck {
    /// Any close of the account, or the company's month close without one.
    Every,
    /// ADR 0053 D4: only the closes of the account that compared a card's bill.
    Bill,
    /// ADR 0053 D7: none. The card's side of a bill's payment, or its undoing, takes the month's
    /// key and may fall in a month the card already closed.
    KeyOnly,
}

/// ADR 0045 R2.1: a month a write touches. With an account, the write is checked against that
/// account's closed horizon; without one, against the company's month close.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PeriodTouch {
    pub company_id: Uuid,
    pub month: NaiveDate,
    pub account_id: Option<Uuid>,
    /// ADR 0045 R9.4, bounded: the company's whole horizon from `month` on, under one company
    /// key instead of one key per month.
    pub from_month: bool,
    pub check: PeriodCheck,
}

impl PeriodTouch {
    pub fn account(company_id: Uuid, account_id: Uuid, date: NaiveDate) -> Self {
        Self {
            company_id,
            month: first_of_month(date),
            account_id: Some(account_id),
            from_month: false,
            check: PeriodCheck::Every,
        }
    }

    pub fn month(company_id: Uuid, date: NaiveDate) -> Self {
        Self {
            company_id,
            month: first_of_month(date),
            account_id: None,
            from_month: false,
            check: PeriodCheck::Every,
        }
    }

    /// The company's month a stock write is dated in; none while `STOCK_LOCK_ACTIVE` is off.
    pub fn stock(company_id: Uuid, date: NaiveDate) -> Option<Self> {
        Self::stock_under(STOCK_LOCK_ACTIVE, company_id, date)
    }

    fn stock_under(lock_active: bool, company_id: Uuid, date: NaiveDate) -> Option<Self> {
        lock_active.then(|| Self::month(company_id, date))
    }

    /// Every closed month of the company at or after `date`'s month (a new account, an opening
    /// change). Locked with the company key, probed with `month >= from`.
    pub fn from_month(company_id: Uuid, date: NaiveDate) -> Self {
        Self {
            company_id,
            month: first_of_month(date),
            account_id: None,
            from_month: true,
            check: PeriodCheck::Every,
        }
    }

    /// ADR 0053 D4: the month of a bill that something enters, leaves or is reversed in.
    pub fn bill(company_id: Uuid, account_id: Uuid, month: NaiveDate) -> Self {
        Self {
            check: PeriodCheck::Bill,
            ..Self::account(company_id, account_id, month)
        }
    }

    /// The same touch with only its key: no close refuses it.
    pub fn key_only(self) -> Self {
        Self {
            check: PeriodCheck::KeyOnly,
            ..self
        }
    }

    /// The account whose closes, whatever they compared, refuse this touch.
    pub fn closable_account(&self) -> Option<Uuid> {
        self.account_id.filter(|_| self.check == PeriodCheck::Every)
    }

    /// The account whose closes by bill refuse this touch.
    pub fn billed_account(&self) -> Option<Uuid> {
        self.account_id.filter(|_| self.check == PeriodCheck::Bill)
    }

    /// A touch of one month (with or without an account), locked with that month's key.
    pub fn is_month_key(&self) -> bool {
        !self.from_month
    }

    pub fn key(&self) -> (Uuid, NaiveDate) {
        (self.company_id, self.month)
    }
}

/// A refused period: an (account, month) under the account's closed horizon, or a closed month of
/// the company (ADR 0045 R9.3: a live month close).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosedPeriod {
    Account { account_id: Uuid, month: NaiveDate },
    Month { month: NaiveDate },
}

impl ClosedPeriod {
    pub fn month(&self) -> NaiveDate {
        match self {
            ClosedPeriod::Account { month, .. } | ClosedPeriod::Month { month } => *month,
        }
    }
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
    fn a_stock_write_touches_its_month_only_while_the_stock_lock_is_on() {
        let company_id = Uuid::now_v7();
        let on = date("2026-10-31");

        assert_eq!(
            PeriodTouch::stock_under(true, company_id, on),
            Some(PeriodTouch::month(company_id, on))
        );
        assert_eq!(PeriodTouch::stock_under(false, company_id, on), None);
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
    fn a_bill_touch_is_refused_only_by_the_closes_that_compared_a_bill() {
        let (company_id, account_id) = (Uuid::now_v7(), Uuid::now_v7());

        let bill = PeriodTouch::bill(company_id, account_id, date("2026-10-01"));
        let account = PeriodTouch::account(company_id, account_id, date("2026-10-01"));

        assert_eq!(bill.key(), account.key());
        assert!(bill.is_month_key());
        assert_eq!(
            (bill.closable_account(), bill.billed_account()),
            (None, Some(account_id))
        );
        assert_eq!(
            (account.closable_account(), account.billed_account()),
            (Some(account_id), None)
        );
    }

    #[test]
    fn a_horizon_touch_is_not_a_month_key() {
        let touch = PeriodTouch::from_month(Uuid::now_v7(), date("0001-01-01"));

        assert!(!touch.is_month_key());
        assert!(PeriodTouch::month(Uuid::now_v7(), date("2026-10-10")).is_month_key());
        assert_eq!(touch.account_id, None);
    }

    #[test]
    fn a_closed_period_tells_its_month() {
        let account_id = Uuid::now_v7();
        assert_eq!(
            ClosedPeriod::Account {
                account_id,
                month: date("2026-10-01")
            }
            .month(),
            date("2026-10-01")
        );
        assert_eq!(
            ClosedPeriod::Month {
                month: date("2026-09-01")
            }
            .month(),
            date("2026-09-01")
        );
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
