use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::purchase_repository::{
    GrainPurchases, PurchaseFilter, PurchaseRepository,
};
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::value_objects::producer_grain::ProducerGrain;

pub(super) fn purchases_of<'a>(
    purchases: &'a [Purchase],
    grain: &'a ProducerGrain,
) -> impl Iterator<Item = &'a Purchase> {
    purchases.iter().filter(move |purchase| {
        purchase.company_id() == grain.company_id
            && purchase.producer_id() == grain.producer_id
            && purchase.product_id() == grain.product_id
            && purchase.harvest_id() == grain.harvest_id
    })
}

#[async_trait]
impl PurchaseRepository for FakeFinance {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Purchase>, RepositoryError> {
        Ok(self
            .state()
            .purchases
            .iter()
            .find(|purchase| purchase.company_id() == company_id && purchase.id() == id)
            .cloned())
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Purchase>, RepositoryError> {
        Ok(self
            .state()
            .purchases
            .iter()
            .filter(|purchase| purchase.company_id() == company_id && ids.contains(&purchase.id()))
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PurchaseFilter,
        page: &PageRequest,
    ) -> Result<Page<Purchase>, RepositoryError> {
        let mut purchases: Vec<Purchase> = self
            .state()
            .purchases
            .iter()
            .filter(|purchase| purchase.company_id() == company_id)
            .filter(|purchase| {
                filter
                    .producer_id
                    .is_none_or(|id| purchase.producer_id() == id)
                    && filter
                        .product_id
                        .is_none_or(|id| purchase.product_id() == id)
                    && filter
                        .harvest_id
                        .is_none_or(|id| purchase.harvest_id() == Some(id))
                    && filter
                        .status
                        .is_none_or(|status| purchase.status() == status)
                    && filter.period.contains(purchase.purchased_on())
                    && filter
                        .contract_id
                        .is_none_or(|id| purchase.contract_id() == Some(id))
            })
            .cloned()
            .collect();
        purchases.sort_by_key(|purchase| {
            std::cmp::Reverse((
                purchase.purchased_on(),
                purchase.created_at(),
                purchase.id(),
            ))
        });
        Ok(paginate(purchases, page))
    }

    async fn of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Purchase>, RepositoryError> {
        let mut purchases: Vec<Purchase> = self
            .state()
            .purchases
            .iter()
            .filter(|purchase| {
                purchase.company_id() == company_id && purchase.contract_id() == Some(contract_id)
            })
            .cloned()
            .collect();
        purchases.sort_by_key(|purchase| {
            (
                purchase.purchased_on(),
                purchase.created_at(),
                purchase.id(),
            )
        });
        Ok(purchases)
    }

    async fn of_grain(&self, grain: &ProducerGrain) -> Result<GrainPurchases, RepositoryError> {
        let state = self.state();
        Ok(GrainPurchases {
            count: purchases_of(&state.purchases, grain).count() as i64,
            waiting: purchases_of(&state.purchases, grain)
                .filter(|purchase| purchase.stock_movement_id().is_none() && !purchase.is_undone())
                .map(|purchase| (purchase.id(), purchase.quantity()))
                .collect(),
        })
    }
}
