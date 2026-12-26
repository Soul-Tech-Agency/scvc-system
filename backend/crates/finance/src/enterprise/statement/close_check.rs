use chrono::NaiveDate;

use crate::enterprise::entities::bank_statement::BalanceSource;
use crate::enterprise::value_objects::statement_mode::StatementMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComparedSource {
    Ledger,
    Typed,
    Counted,
    /// ADR 0053 D7: the printed total of a credit card's bill.
    Bill,
}

impl ComparedSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            ComparedSource::Ledger => "ledger",
            ComparedSource::Typed => "typed",
            ComparedSource::Counted => "counted",
            ComparedSource::Bill => "bill",
        }
    }
}

impl From<BalanceSource> for ComparedSource {
    fn from(source: BalanceSource) -> Self {
        match source {
            BalanceSource::File => ComparedSource::Ledger,
            BalanceSource::Typed => ComparedSource::Typed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountState {
    Open,
    Reconciled,
    Closed,
    Reopened,
}

impl AccountState {
    pub fn as_str(&self) -> &'static str {
        match self {
            AccountState::Open => "open",
            AccountState::Reconciled => "reconciled",
            AccountState::Closed => "closed",
            AccountState::Reopened => "reopened",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseBlock {
    PeriodAlreadyClosed,
    PeriodNotEnded,
    FirstCloseMonthMissing,
    PeriodCloseOrder { month: Option<NaiveDate> },
    StatementMissing,
    StatementBalanceMissing,
    PeriodNotReconciled { differences: usize, difference: i64 },
}

impl CloseBlock {
    pub fn code(&self) -> &'static str {
        match self {
            CloseBlock::PeriodAlreadyClosed => "period_already_closed",
            CloseBlock::PeriodNotEnded => "period_not_ended",
            CloseBlock::FirstCloseMonthMissing => "first_close_month_missing",
            CloseBlock::PeriodCloseOrder { .. } => "period_close_order",
            CloseBlock::StatementMissing => "statement_missing",
            CloseBlock::StatementBalanceMissing => "statement_balance_missing",
            CloseBlock::PeriodNotReconciled { .. } => "period_not_reconciled",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CloseFacts {
    pub month: NaiveDate,
    pub current_month: NaiveDate,
    pub mode: StatementMode,
    pub first_close_month: Option<NaiveDate>,
    pub live_close: bool,
    pub previous_closed: bool,
    pub next_to_close: Option<NaiveDate>,
    pub has_statement: bool,
    pub statement_balance: Option<i64>,
    pub system_balance: i64,
    pub differences: usize,
}

impl CloseFacts {
    pub fn difference(&self) -> Option<i64> {
        self.statement_balance
            .map(|statement| statement - self.system_balance)
    }

    pub fn reconciled(&self) -> bool {
        self.mode == StatementMode::WithStatement
            && self.has_statement
            && self.differences == 0
            && self.difference() == Some(0)
    }

    pub fn check(&self) -> Result<(), CloseBlock> {
        if self.live_close {
            return Err(CloseBlock::PeriodAlreadyClosed);
        }
        if self.month >= self.current_month {
            return Err(CloseBlock::PeriodNotEnded);
        }
        let first = self
            .first_close_month
            .ok_or(CloseBlock::FirstCloseMonthMissing)?;
        if self.month < first {
            return Err(CloseBlock::PeriodCloseOrder { month: None });
        }
        if self.month > first && !self.previous_closed {
            return Err(CloseBlock::PeriodCloseOrder {
                month: self.next_to_close.or(Some(first)),
            });
        }
        if self.mode == StatementMode::WithoutStatement {
            return Ok(());
        }
        if !self.has_statement {
            return Err(CloseBlock::StatementMissing);
        }
        let difference = self
            .difference()
            .ok_or(CloseBlock::StatementBalanceMissing)?;
        if self.differences > 0 || difference != 0 {
            return Err(CloseBlock::PeriodNotReconciled {
                differences: self.differences,
                difference,
            });
        }
        Ok(())
    }

    pub fn state(&self, reopened: bool) -> AccountState {
        if self.live_close {
            AccountState::Closed
        } else if reopened {
            AccountState::Reopened
        } else if self.reconciled() {
            AccountState::Reconciled
        } else {
            AccountState::Open
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    fn reconciled_july() -> CloseFacts {
        CloseFacts {
            month: day("2026-07-01"),
            current_month: day("2026-12-01"),
            mode: StatementMode::WithStatement,
            first_close_month: Some(day("2026-07-01")),
            live_close: false,
            previous_closed: false,
            next_to_close: None,
            has_statement: true,
            statement_balance: Some(39_500),
            system_balance: 39_500,
            differences: 0,
        }
    }

    #[test]
    fn a_reconciled_first_month_may_close() {
        let facts = reconciled_july();
        assert_eq!(facts.check(), Ok(()));
        assert_eq!(facts.state(false), AccountState::Reconciled);
    }

    #[test]
    fn a_reopened_month_reads_reopened_even_when_reconciled() {
        let facts = reconciled_july();
        assert_eq!(facts.state(true), AccountState::Reopened);
        assert_eq!(facts.check(), Ok(()));
    }

    #[test]
    fn a_live_close_is_already_closed() {
        let facts = CloseFacts {
            live_close: true,
            ..reconciled_july()
        };
        assert_eq!(facts.check(), Err(CloseBlock::PeriodAlreadyClosed));
        assert_eq!(facts.state(true), AccountState::Closed);
    }

    #[test]
    fn the_current_month_has_not_ended() {
        let facts = CloseFacts {
            current_month: day("2026-07-01"),
            ..reconciled_july()
        };
        assert_eq!(facts.check(), Err(CloseBlock::PeriodNotEnded));
    }

    #[test]
    fn an_account_without_first_month_cannot_close() {
        let facts = CloseFacts {
            first_close_month: None,
            ..reconciled_july()
        };
        assert_eq!(facts.check(), Err(CloseBlock::FirstCloseMonthMissing));
    }

    #[test]
    fn a_month_before_the_first_or_after_an_open_month_waits() {
        let early = CloseFacts {
            first_close_month: Some(day("2026-08-01")),
            ..reconciled_july()
        };
        assert_eq!(
            early.check(),
            Err(CloseBlock::PeriodCloseOrder { month: None })
        );
        let later = CloseFacts {
            first_close_month: Some(day("2026-05-01")),
            ..reconciled_july()
        };
        assert_eq!(
            later.check(),
            Err(CloseBlock::PeriodCloseOrder {
                month: Some(day("2026-05-01"))
            })
        );
        let partly = CloseFacts {
            next_to_close: Some(day("2026-06-01")),
            ..later
        };
        assert_eq!(
            partly.check(),
            Err(CloseBlock::PeriodCloseOrder {
                month: Some(day("2026-06-01"))
            })
        );
        let ordered = CloseFacts {
            previous_closed: true,
            ..later
        };
        assert_eq!(ordered.check(), Ok(()));
    }

    #[test]
    fn a_statement_account_needs_its_statement_and_balance() {
        let missing = CloseFacts {
            has_statement: false,
            statement_balance: None,
            ..reconciled_july()
        };
        assert_eq!(missing.check(), Err(CloseBlock::StatementMissing));
        let no_balance = CloseFacts {
            statement_balance: None,
            ..reconciled_july()
        };
        assert_eq!(no_balance.check(), Err(CloseBlock::StatementBalanceMissing));
        assert_eq!(no_balance.state(false), AccountState::Open);
    }

    #[test]
    fn differences_or_a_balance_gap_are_not_reconciled() {
        let gap = CloseFacts {
            system_balance: 39_000,
            ..reconciled_july()
        };
        assert_eq!(
            gap.check(),
            Err(CloseBlock::PeriodNotReconciled {
                differences: 0,
                difference: 500
            })
        );
        let lists = CloseFacts {
            differences: 2,
            ..reconciled_july()
        };
        assert_eq!(
            lists.check(),
            Err(CloseBlock::PeriodNotReconciled {
                differences: 2,
                difference: 0
            })
        );
        assert_eq!(lists.state(true), AccountState::Reopened);
    }

    #[test]
    fn the_statement_balance_source_names_the_stored_close_source() {
        assert_eq!(ComparedSource::from(BalanceSource::File).as_str(), "ledger");
        assert_eq!(ComparedSource::from(BalanceSource::Typed).as_str(), "typed");
        assert_eq!(ComparedSource::Counted.as_str(), "counted");
        assert_eq!(ComparedSource::Bill.as_str(), "bill");
    }

    #[test]
    fn an_account_without_statement_skips_the_statement_checks() {
        let facts = CloseFacts {
            mode: StatementMode::WithoutStatement,
            has_statement: false,
            statement_balance: None,
            ..reconciled_july()
        };
        assert_eq!(facts.check(), Ok(()));
        assert_eq!(facts.state(false), AccountState::Open);
    }
}
