use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use super::unit_of_work::Stored;
use crate::enterprise::entities::credit_card::{
    BillFigures, CardBill, CardEntry, CardTerm, CreditCard,
};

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
}

/// Where one installment of a settlement paid with a credit card fell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettlementBill {
    pub bill_id: Uuid,
    pub installment: i16,
    pub amount: i64,
    pub due_on: NaiveDate,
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

    /// Every bill of a card, by month.
    async fn figures(
        &self,
        company_id: Uuid,
        card_id: Uuid,
    ) -> Result<Vec<BillFigures>, RepositoryError>;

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
}
