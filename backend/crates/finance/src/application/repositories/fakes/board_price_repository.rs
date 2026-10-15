use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, State, paginate};
use crate::application::repositories::traits::board_price_repository::{
    BoardPriceFilter, BoardPriceRepository,
};
use crate::enterprise::entities::board_price::BoardPrice;

fn in_effect(
    state: &State,
    company_id: Uuid,
    product_id: Uuid,
    moment: DateTime<Utc>,
) -> Option<BoardPrice> {
    state
        .board_prices
        .iter()
        .filter(|entry| {
            entry.company_id() == company_id
                && entry.product_id() == product_id
                && entry.effective_at() <= moment
        })
        .max_by_key(|entry| (entry.effective_at(), entry.id()))
        .cloned()
}

#[async_trait]
impl BoardPriceRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<BoardPrice>, RepositoryError> {
        Ok(self
            .state()
            .board_prices
            .iter()
            .find(|entry| entry.company_id() == company_id && entry.id() == id)
            .cloned())
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<BoardPrice>, RepositoryError> {
        Ok(self
            .state()
            .board_prices
            .iter()
            .filter(|entry| entry.company_id() == company_id && ids.contains(&entry.id()))
            .cloned()
            .collect())
    }

    async fn in_effect_at(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        moment: DateTime<Utc>,
    ) -> Result<Option<BoardPrice>, RepositoryError> {
        Ok(in_effect(&self.state(), company_id, product_id, moment))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &BoardPriceFilter,
        page: &PageRequest,
    ) -> Result<Page<BoardPrice>, RepositoryError> {
        let state = self.state();
        let mut entries: Vec<BoardPrice> = state
            .board_prices
            .iter()
            .filter(|entry| entry.company_id() == company_id)
            .filter(|entry| {
                filter.product_id.is_none_or(|id| entry.product_id() == id)
                    && filter.from.is_none_or(|from| entry.effective_at() >= from)
                    && filter.to.is_none_or(|to| entry.effective_at() <= to)
                    && filter.in_effect_at.is_none_or(|moment| {
                        in_effect(&state, company_id, entry.product_id(), moment)
                            .is_some_and(|current| current.id() == entry.id())
                    })
                    && filter.in_effect_on.is_none_or(|day| {
                        (entry.effective_at() >= day.starts_at
                            && entry.effective_at() <= day.ends_at)
                            || in_effect(&state, company_id, entry.product_id(), day.starts_at)
                                .is_some_and(|current| current.id() == entry.id())
                    })
            })
            .cloned()
            .collect();
        entries.sort_by_key(|entry| std::cmp::Reverse((entry.effective_at(), entry.id())));
        Ok(paginate(entries, page))
    }

    async fn exists_at(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        effective_at: DateTime<Utc>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.state().board_prices.iter().any(|entry| {
            entry.company_id() == company_id
                && entry.product_id() == product_id
                && entry.effective_at() == effective_at
        }))
    }

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        let state = self.state();
        Ok(state.purchases.iter().any(|purchase| {
            purchase.company_id() == company_id
                && (purchase.item().board_price_id() == Some(id)
                    || purchase
                        .spot_price()
                        .is_some_and(|spot| spot.board_price_id() == id))
        }) || state.sales.iter().any(|sale| {
            sale.company_id() == company_id
                && sale
                    .items()
                    .iter()
                    .any(|item| item.board_price_id() == Some(id))
        }))
    }
}
