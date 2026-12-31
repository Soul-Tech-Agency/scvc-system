use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{PageRequest, RepositoryError};
use uuid::Uuid;

use super::title_repository::TitleFilter;
use super::unit_of_work::Stored;
use crate::enterprise::entities::credit_card::{
    BillFigures, BillPayment, CardBill, CardEntry, CardTerm, CreditCard, ExpenseRefund,
};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::card_entry_kind::CardEntryKind;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

/// Step 4 of ADR 0053 D4's lock order: the credit card's row, locked, and only then the card's
/// version compared with the one the use case decided on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreditCardLock {
    pub card_id: Uuid,
    pub company_id: Uuid,
    pub version: i64,
    /// The card is being removed: nothing owed on any bill.
    pub nothing_owed: bool,
}

/// New days, with the bills they re-date as the use case read them; a bill that entered since
/// then makes the commit a conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermsChange {
    pub card_id: Uuid,
    pub company_id: Uuid,
    pub term: CardTerm,
    /// The closing of the bill that was the current one.
    pub current_closes_on: NaiveDate,
    pub bills: Vec<CardBill>,
}

/// ADR 0053 D4: the writes of the credit cards.
#[derive(Debug, Clone, Default)]
pub struct CreditChanges {
    pub locks: Vec<CreditCardLock>,
    pub cards: Vec<CreditCard>,
    pub limits: Vec<CreditCard>,
    pub terms: Vec<TermsChange>,
    /// Written before the entries, each only when its card has no bill of that month yet.
    pub bills: Vec<CardBill>,
    pub entries: Vec<Stored<CardEntry>>,
    pub moves: Vec<CardMove>,
    pub carries: Vec<CardCarry>,
    pub refunds: Vec<RefundChange>,
    pub payments: Vec<PaymentChange>,
}

/// An entry moved as a whole to other bills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardMove {
    pub before: CardEntry,
    pub after: CardEntry,
}

/// All that a bill has open, taken to the next ones. Refused as `BILL_OPEN_CHANGED` when, under
/// the card's lock, the bill no longer has this amount open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardCarry {
    pub entry: CardEntry,
    pub from_bill_id: Uuid,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefundChange {
    /// Refused as `REFUND_OVER_PURCHASE` when, under the card's lock, the entry refunded has less
    /// than this left.
    New {
        refund: ExpenseRefund,
        entry_id: Option<Uuid>,
    },
    Reversed {
        id: Uuid,
        company_id: Uuid,
        reversed_at: DateTime<Utc>,
    },
}

impl CreditChanges {
    /// The touch of a transaction these changes write: only the month's key for the card's side
    /// of a payment, found by the payment and not by the transaction's origin (ADR 0053 D7).
    pub fn transaction_touch(&self, transaction_id: Uuid, touch: PeriodTouch) -> PeriodTouch {
        if self
            .payments
            .iter()
            .any(|change| change.payment().card_transaction_id == transaction_id)
        {
            touch.key_only()
        } else {
            touch
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaymentChange {
    /// Refused as `BILL_OPEN_CHANGED` when, under the card's lock, the bill no longer has this
    /// amount open.
    Paid {
        payment: BillPayment,
        expected_open_amount: i64,
    },
    /// Refused as `CREDIT_IN_CHECKED_BILL` when, under the card's lock, a checked bill lost the
    /// credit this payment passed on.
    Undone(BillPayment),
}

impl PaymentChange {
    pub fn payment(&self) -> &BillPayment {
        match self {
            PaymentChange::Paid { payment, .. } | PaymentChange::Undone(payment) => payment,
        }
    }
}

pub const REFUND_OVER_PURCHASE: &str = "card_refund_over_purchase";
pub const BILL_OPEN_CHANGED: &str = "card_bill_open_amount";
pub const CREDIT_IN_CHECKED_BILL: &str = "card_credit_in_closed_bill";

/// Where one installment on a credit card fell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettlementBill {
    pub bill_id: Uuid,
    pub installment: i16,
    pub amount: i64,
    pub due_on: NaiveDate,
}

/// A live entry, with its transaction and its bills in installment order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryView {
    pub entry: CardEntry,
    pub occurred_on: Option<NaiveDate>,
    pub description: Option<String>,
    pub origin: Option<TransactionOrigin>,
    /// Of a payroll title or category, a refund of one included.
    pub payroll: bool,
    /// The live refunds of a purchase or a charge.
    pub refunded: i64,
    pub bills: Vec<SettlementBill>,
}

impl EntryView {
    pub fn amount(&self) -> i64 {
        self.entry.installments.iter().map(|part| part.amount).sum()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedBill {
    pub figures: BillFigures,
    pub card_name: String,
}

/// One installment on a bill, a reversed one included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillLine {
    pub entry_id: Uuid,
    pub kind: CardEntryKind,
    /// The title paid, or the transaction's own; `None` for what was already owed when the card
    /// started and for the rest of another bill.
    pub description: Option<String>,
    /// The due date of the bill a `carry` came from.
    pub carried_from: Option<NaiveDate>,
    pub shift: i16,
    pub occurred_on: Option<NaiveDate>,
    pub installment: i16,
    pub installments: i64,
    pub amount: i64,
    pub title_id: Option<Uuid>,
    pub settlement_id: Option<Uuid>,
    /// The payment of another company with this card, and that company's name.
    pub intercompany: Option<(Uuid, String)>,
    /// Its live refund, when the line is one.
    pub intercompany_refund_id: Option<Uuid>,
    /// Of a payroll title or category, a refund of one included.
    pub payroll: bool,
    pub reversed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillPaymentView {
    pub id: Uuid,
    pub amount: i64,
    pub interest: i64,
    pub paid_on: NaiveDate,
    pub account_id: Uuid,
    pub account_name: String,
    pub reversed: bool,
    /// A standing payment without a comprovante or recibo.
    pub missing_receipt: bool,
    /// Who has no Folha can't see one of its documents, or wouldn't see a new one.
    pub documents_restricted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillDetail {
    pub bill: NamedBill,
    /// It ever had a purchase of a payroll title.
    pub payroll: bool,
    pub lines: Vec<BillLine>,
    pub payments: Vec<BillPaymentView>,
    pub carries: Vec<BillCarry>,
}

/// The rest of a bill taken to the next ones, a reversed one included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillCarry {
    pub entry_id: Uuid,
    pub amount: i64,
    pub parts: i64,
    /// The due date of the first bill that received a part.
    pub first_due_on: NaiveDate,
    pub reversed: bool,
}

/// An item of Contas a pagar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payable {
    Title(Box<Title>),
    Bill(Box<NamedBill>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayablePage {
    pub items: Vec<Payable>,
    pub total: i64,
    pub open_amount: i64,
    pub overdue_amount: i64,
}

#[async_trait]
pub trait CreditCardRepository: Send + Sync {
    /// The cards whose own account is one of these, removed or not.
    async fn of_accounts(
        &self,
        company_id: Uuid,
        account_ids: &[Uuid],
    ) -> Result<Vec<CreditCard>, RepositoryError>;

    /// The last live month each of these accounts closed by comparing its bill.
    async fn bills_closed_through(
        &self,
        company_id: Uuid,
        account_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, NaiveDate>, RepositoryError>;

    /// The live months the account closed by comparing its bill.
    async fn checked_months(
        &self,
        company_id: Uuid,
        account_id: Uuid,
    ) -> Result<Vec<NaiveDate>, RepositoryError>;

    /// A payment not reversed.
    async fn payment(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<BillPayment>, RepositoryError>;

    /// The transaction is the interest of a payment not reversed.
    async fn is_interest(
        &self,
        company_id: Uuid,
        transaction_id: Uuid,
    ) -> Result<bool, RepositoryError>;

    /// Every bill of a card, by month.
    async fn figures(
        &self,
        company_id: Uuid,
        card_id: Uuid,
    ) -> Result<Vec<BillFigures>, RepositoryError>;

    async fn entry(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<EntryView>, RepositoryError>;

    /// The live entry of a transaction.
    async fn entry_of(
        &self,
        company_id: Uuid,
        transaction_id: Uuid,
    ) -> Result<Option<CardEntry>, RepositoryError>;

    /// By settlement, in installment order.
    async fn bills_of_settlements(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<SettlementBill>>, RepositoryError>;

    /// The bill, its lines and its payments, in one snapshot. A document also linked to a title of
    /// one of `hidden_partners` counts as restricted.
    async fn bill(
        &self,
        company_id: Uuid,
        id: Uuid,
        hidden_partners: &[Uuid],
    ) -> Result<Option<BillDetail>, RepositoryError>;

    /// The live entries dated in the period, each by its first installment, that aren't on the
    /// bill of `month`, with the due date of the bill they are on.
    async fn entries_outside(
        &self,
        company_id: Uuid,
        card_id: Uuid,
        month: NaiveDate,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<(BillLine, NaiveDate)>, RepositoryError>;

    /// The payable titles and the bills that hold something, in one order, one page and one
    /// snapshot; a filter that only a title answers leaves the bills out.
    async fn payables(
        &self,
        company_id: Uuid,
        filter: &TitleFilter,
        today: NaiveDate,
        page: &PageRequest,
    ) -> Result<PayablePage, RepositoryError>;
}
