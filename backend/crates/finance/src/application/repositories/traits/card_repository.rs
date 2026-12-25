use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::card::Card;
use crate::enterprise::entities::credit_card::{BillFigures, CreditCard};
use crate::enterprise::value_objects::card_kind::CardKind;

/// The credit side of a card: what its account holds and the bill of today, `None` while nothing
/// entered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditView {
    pub card: CreditCard,
    pub balance: i64,
    pub current_bill: Option<BillFigures>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardView {
    pub card: Card,
    pub bank_account_name: String,
    pub credit: Option<CreditView>,
}

/// The card a payment was made with, as payments and statement lines show it: never its digits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardLabel {
    pub id: Uuid,
    pub name: String,
    pub kind: CardKind,
}

#[async_trait]
pub trait CardRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<CardView>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CardView>, RepositoryError>;

    /// The name of a card not removed that debits this account; with `any`, of a removed one too.
    async fn name_on_account(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        any: bool,
    ) -> Result<Option<String>, RepositoryError>;

    /// A card's label, also when the card was removed.
    async fn label(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<CardLabel>, RepositoryError>;

    /// By transaction, only while it is still on the account its card was marked for.
    async fn of_transactions(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, CardLabel>, RepositoryError>;

    /// By settlement, through its transaction, by the same rule.
    async fn of_settlements(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, CardLabel>, RepositoryError>;
}
