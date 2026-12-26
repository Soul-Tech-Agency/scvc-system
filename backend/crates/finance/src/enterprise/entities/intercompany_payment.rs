use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

/// Which side of a payment a company is (ADR 0025 Decision 3): the expense's company B, which paid
/// its payable, or the account's company A, whose offered account the money left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentSide {
    Expense,
    Account,
}

impl PaymentSide {
    pub fn as_str(&self) -> &'static str {
        match self {
            PaymentSide::Expense => "expense",
            PaymentSide::Account => "account",
        }
    }
}

/// B's rows of the payment; `None` on the payment once B is purged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpenseSide {
    pub company_id: Uuid,
    pub settlement_id: Uuid,
    pub payable_title_id: Uuid,
}

/// A's rows of the payment; `None` on the payment once A is purged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountSide {
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub transaction_id: Uuid,
    pub receivable_title_id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaymentReversal {
    pub deleted_at: DateTime<Utc>,
    pub deleted_by: Uuid,
}

/// The names as they were at creation (Q-5, AC-11, AC-23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentSnapshots {
    pub expense_company_name: String,
    pub account_company_name: String,
    pub account_name: String,
    /// The B title's description, shown to A (AC-11; D1.7 I-1).
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntercompanyPaymentData {
    pub id: Uuid,
    pub link_id: Option<Uuid>,
    pub expense: Option<ExpenseSide>,
    pub account: Option<AccountSide>,
    pub snapshots: PaymentSnapshots,
    pub net_amount: i64,
    pub settled_on: NaiveDate,
    /// Whether the title it paid was a payroll one at the payment; `None` when that isn't known, and
    /// then it follows the payroll rule (ADR 0053 D10).
    pub payroll: Option<bool>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub reversal: Option<PaymentReversal>,
}

/// One row shared by the two companies of a payment made with another company's offered account
/// (ADR 0025 Decision 3, Delta 3b). Each side's columns are nulled by that side's purge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntercompanyPayment {
    data: IntercompanyPaymentData,
}

impl IntercompanyPayment {
    pub fn new(data: IntercompanyPaymentData) -> Self {
        Self { data }
    }

    pub fn restore(data: IntercompanyPaymentData) -> Self {
        Self { data }
    }

    pub fn id(&self) -> Uuid {
        self.data.id
    }

    pub fn link_id(&self) -> Option<Uuid> {
        self.data.link_id
    }

    pub fn expense(&self) -> Option<ExpenseSide> {
        self.data.expense
    }

    pub fn account(&self) -> Option<AccountSide> {
        self.data.account
    }

    pub fn snapshots(&self) -> &PaymentSnapshots {
        &self.data.snapshots
    }

    pub fn net_amount(&self) -> i64 {
        self.data.net_amount
    }

    pub fn settled_on(&self) -> NaiveDate {
        self.data.settled_on
    }

    pub fn payroll(&self) -> Option<bool> {
        self.data.payroll
    }

    pub fn created_by(&self) -> Uuid {
        self.data.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.data.created_at
    }

    pub fn reversal(&self) -> Option<PaymentReversal> {
        self.data.reversal
    }

    pub fn is_reversed(&self) -> bool {
        self.data.reversal.is_some()
    }

    pub fn expense_company_id(&self) -> Option<Uuid> {
        self.data.expense.map(|side| side.company_id)
    }

    pub fn account_company_id(&self) -> Option<Uuid> {
        self.data.account.map(|side| side.company_id)
    }

    /// The company's side of this payment, if it is one.
    pub fn side_of(&self, company_id: Uuid) -> Option<PaymentSide> {
        if self.expense_company_id() == Some(company_id) {
            Some(PaymentSide::Expense)
        } else if self.account_company_id() == Some(company_id) {
            Some(PaymentSide::Account)
        } else {
            None
        }
    }

    /// The other side's company, `None` once it was purged.
    pub fn other_company_id(&self, side: PaymentSide) -> Option<Uuid> {
        match side {
            PaymentSide::Expense => self.account_company_id(),
            PaymentSide::Account => self.expense_company_id(),
        }
    }

    /// The other company's name as it was at creation.
    pub fn other_company_name(&self, side: PaymentSide) -> &str {
        match side {
            PaymentSide::Expense => &self.data.snapshots.account_company_name,
            PaymentSide::Account => &self.data.snapshots.expense_company_name,
        }
    }

    pub fn reverse(&mut self, deleted_by: Uuid, deleted_at: DateTime<Utc>) {
        if self.data.reversal.is_none() {
            self.data.reversal = Some(PaymentReversal {
                deleted_at,
                deleted_by,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payment() -> IntercompanyPayment {
        IntercompanyPayment::new(IntercompanyPaymentData {
            id: Uuid::now_v7(),
            link_id: Some(Uuid::now_v7()),
            expense: Some(ExpenseSide {
                company_id: Uuid::now_v7(),
                settlement_id: Uuid::now_v7(),
                payable_title_id: Uuid::now_v7(),
            }),
            account: Some(AccountSide {
                company_id: Uuid::now_v7(),
                account_id: Uuid::now_v7(),
                transaction_id: Uuid::now_v7(),
                receivable_title_id: Uuid::now_v7(),
            }),
            snapshots: PaymentSnapshots {
                expense_company_name: "Cerealista Pioneiro".to_string(),
                account_company_name: "Fazenda São Carlos".to_string(),
                account_name: "Cartão SCVC".to_string(),
                description: "Peças do secador".to_string(),
            },
            net_amount: 125_000,
            settled_on: "2026-11-11".parse().unwrap(),
            payroll: Some(false),
            created_by: Uuid::now_v7(),
            created_at: Utc::now(),
            reversal: None,
        })
    }

    #[test]
    fn each_company_sees_its_side_and_the_other_by_its_snapshot_name() {
        let payment = payment();
        let expense = payment.expense_company_id().unwrap();
        let account = payment.account_company_id().unwrap();

        assert_eq!(payment.side_of(expense), Some(PaymentSide::Expense));
        assert_eq!(payment.side_of(account), Some(PaymentSide::Account));
        assert_eq!(payment.side_of(Uuid::now_v7()), None);
        assert_eq!(
            payment.other_company_id(PaymentSide::Expense),
            Some(account)
        );
        assert_eq!(
            payment.other_company_name(PaymentSide::Expense),
            "Fazenda São Carlos"
        );
        assert_eq!(
            payment.other_company_name(PaymentSide::Account),
            "Cerealista Pioneiro"
        );
    }

    #[test]
    fn a_reversal_is_recorded_once() {
        let mut payment = payment();
        let first = Uuid::now_v7();
        payment.reverse(first, Utc::now());
        payment.reverse(Uuid::now_v7(), Utc::now());

        assert!(payment.is_reversed());
        assert_eq!(payment.reversal().unwrap().deleted_by, first);
    }
}
