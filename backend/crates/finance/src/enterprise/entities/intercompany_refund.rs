use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use super::intercompany_payment::PaymentSide;

/// B's rows of the refund; `None` on the refund once B is purged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefundExpenseSide {
    pub company_id: Uuid,
    pub refund_id: Uuid,
    /// The offset that lowered B's payable, when something of it was open.
    pub reduction_id: Option<Uuid>,
    /// What A now owes B, when the debt didn't cover the refund.
    pub receivable_id: Option<Uuid>,
}

/// A's rows of the refund; `None` on the refund once A is purged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefundAccountSide {
    pub company_id: Uuid,
    pub transaction_id: Uuid,
    /// The offset that lowered A's receivable, when something of it was open.
    pub reduction_id: Option<Uuid>,
    /// What A now owes B, when the debt didn't cover the refund.
    pub payable_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefundReversal {
    pub reversed_by: Uuid,
    pub reversed_at: DateTime<Utc>,
}

/// A refund, printed on A's bill, of what B paid with A's credit card (ADR 0053 D10): one row
/// shared by the two companies. Never edited: only reversed, once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntercompanyRefund {
    pub id: Uuid,
    pub payment_id: Uuid,
    pub amount: i64,
    /// How much of it lowered the debt between the companies; A owes B the rest.
    pub reduced_amount: i64,
    pub payroll: bool,
    pub refunded_on: NaiveDate,
    pub expense: Option<RefundExpenseSide>,
    pub account: Option<RefundAccountSide>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub reversal: Option<RefundReversal>,
}

impl IntercompanyRefund {
    pub fn is_reversed(&self) -> bool {
        self.reversal.is_some()
    }

    pub fn reverse(&mut self, by: Uuid) {
        self.reversal.get_or_insert(RefundReversal {
            reversed_by: by,
            reversed_at: Utc::now(),
        });
    }

    pub fn side_of(&self, company_id: Uuid) -> Option<PaymentSide> {
        if self
            .expense
            .is_some_and(|side| side.company_id == company_id)
        {
            Some(PaymentSide::Expense)
        } else if self
            .account
            .is_some_and(|side| side.company_id == company_id)
        {
            Some(PaymentSide::Account)
        } else {
            None
        }
    }

    /// The titles born with the refund, for what the debt didn't cover.
    pub fn reverse_debts(&self) -> Vec<Uuid> {
        self.expense
            .and_then(|side| side.receivable_id)
            .into_iter()
            .chain(self.account.and_then(|side| side.payable_id))
            .collect()
    }
}
