use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, State, paginate};
use crate::application::repositories::traits::card_repository::{
    CardLabel, CardRepository, CardView,
};
use crate::enterprise::entities::card::Card;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

fn view(state: &State, card: &Card) -> CardView {
    CardView {
        card: card.clone(),
        bank_account_name: state
            .accounts
            .iter()
            .find(|account| account.id() == card.bank_account_id())
            .map(|account| account.name().to_string())
            .unwrap_or_default(),
        credit: None,
    }
}

fn label(state: &State, company_id: Uuid, transaction_id: Uuid) -> Option<CardLabel> {
    let transaction = state
        .transactions
        .iter()
        .find(|stored| stored.id() == transaction_id && stored.company_id() == company_id)?;
    let mark = state.card_marks.iter().find(|mark| {
        mark.transaction_id == transaction_id && mark.account_id == transaction.account_id()
    })?;
    let card = state
        .cards
        .iter()
        .find(|card| Some(card.id()) == mark.card_id)?;
    Some(label_of(card))
}

fn label_of(card: &Card) -> CardLabel {
    CardLabel {
        id: card.id(),
        name: card.name().to_string(),
        kind: card.kind(),
    }
}

#[async_trait]
impl CardRepository for FakeFinance {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<CardView>, RepositoryError> {
        let state = self.state();
        Ok(state
            .cards
            .iter()
            .find(|card| card.company_id() == company_id && card.id() == id && !card.is_removed())
            .map(|card| view(&state, card)))
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CardView>, RepositoryError> {
        let state = self.state();
        let mut cards: Vec<CardView> = state
            .cards
            .iter()
            .filter(|card| card.company_id() == company_id && !card.is_removed())
            .map(|card| view(&state, card))
            .collect();
        cards.sort_by(|a, b| (a.card.name(), a.card.id()).cmp(&(b.card.name(), b.card.id())));
        Ok(paginate(cards, page))
    }

    async fn name_on_account(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        any: bool,
    ) -> Result<Option<String>, RepositoryError> {
        Ok(self
            .state()
            .cards
            .iter()
            .find(|card| {
                card.company_id() == company_id
                    && card.bank_account_id() == account_id
                    && (any || !card.is_removed())
            })
            .map(|card| card.name().to_string()))
    }

    async fn label(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CardLabel>, RepositoryError> {
        Ok(self
            .state()
            .cards
            .iter()
            .find(|card| card.company_id() == company_id && card.id() == id)
            .map(label_of))
    }

    async fn of_transactions(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, CardLabel>, RepositoryError> {
        let state = self.state();
        Ok(ids
            .iter()
            .filter_map(|id| Some((*id, label(&state, company_id, *id)?)))
            .collect())
    }

    async fn of_settlements(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, CardLabel>, RepositoryError> {
        let state = self.state();
        Ok(state
            .transactions
            .iter()
            .filter_map(|transaction| match transaction.origin() {
                TransactionOrigin::Settlement(id) if ids.contains(&id) => {
                    Some((id, label(&state, company_id, transaction.id())?))
                }
                _ => None,
            })
            .collect())
    }
}
