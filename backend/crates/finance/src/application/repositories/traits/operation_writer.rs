use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};

use super::{Outcome, TitleChange};
use crate::enterprise::entities::{
    BoardPrice, Freight, InputPurchase, Purchase, Sale, Settings, Settlement, Transaction,
    Withdrawal,
};
use crate::enterprise::value_objects::{CommercialStatus, InputPurchaseStatus, SaleSource};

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
    pub(crate) settings_read: Option<Settings>,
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

impl Changes {
    pub(crate) fn writes_entities(&self) -> bool {
        self.settings.is_some()
            || self.board_price.is_some()
            || !self.purchases.is_empty()
            || !self.sales.is_empty()
            || !self.withdrawals.is_empty()
            || !self.input_purchases.is_empty()
            || !self.freights.is_empty()
            || !self.titles.is_empty()
            || !self.settlements.is_empty()
    }

    pub(crate) fn unaudited(&self) -> bool {
        self.writes_entities() && self.actions.is_empty()
    }

    pub(crate) fn priced_without_settings(&self) -> bool {
        self.settings_read.is_none()
            && (self.settings.is_some()
                || self.board_price.is_some()
                || self
                    .withdrawals
                    .iter()
                    .any(|w| matches!(w, Write::Insert(_)))
                || self.sales.iter().any(
                    |s| matches!(s, Write::Insert(sale) if sale.source() == SaleSource::Transfer),
                ))
    }

    pub(crate) fn refusal(&self) -> Option<RepositoryError> {
        if self.unaudited() {
            return Some(unaudited_error());
        }
        self.priced_without_settings().then(|| {
            RepositoryError::Unexpected("a priced write without the settings it read".into())
        })
    }
}

fn unaudited_error() -> RepositoryError {
    RepositoryError::Unexpected("entity writes without an ActionPerformed".into())
}

#[async_trait]
pub(crate) trait OperationWriter: Send + Sync {
    async fn commit(&self, changes: Changes) -> Result<Outcome<bool>, RepositoryError>;
}
