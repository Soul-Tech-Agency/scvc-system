use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};

use super::{Outcome, TitleChange};
use crate::enterprise::entities::{
    BoardPrice, Freight, InputPurchase, Purchase, Sale, Settings, Settlement, Transaction,
    Withdrawal,
};
use crate::enterprise::value_objects::{CommercialStatus, InputPurchaseStatus};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Write<T, S> {
    Insert(T),
    Update(T, S),
}

impl<T, S> Write<T, S> {
    pub(crate) fn entity(&self) -> &T {
        match self {
            Self::Insert(entity) | Self::Update(entity, _) => entity,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Changes {
    pub(crate) inbox: Option<InboxEntry>,
    pub(crate) settings: Option<Settings>,
    pub(crate) board_price: Option<BoardPrice>,
    pub(crate) purchases: Vec<Write<Purchase, CommercialStatus>>,
    pub(crate) sales: Vec<Write<Sale, CommercialStatus>>,
    pub(crate) withdrawals: Vec<Write<Withdrawal, CommercialStatus>>,
    pub(crate) input_purchases: Vec<Write<InputPurchase, InputPurchaseStatus>>,
    pub(crate) freights: Vec<Write<Freight, ()>>,
    pub(crate) titles: Vec<TitleChange>,
    pub(crate) settlements: Vec<(Settlement, Transaction)>,
    pub(crate) actions: Vec<ActionPerformed>,
    pub(crate) events: Vec<EventEnvelope>,
}

#[async_trait]
pub(crate) trait OperationWriter: Send + Sync {
    async fn commit(&self, changes: Changes) -> Result<Outcome<bool>, RepositoryError>;
}
