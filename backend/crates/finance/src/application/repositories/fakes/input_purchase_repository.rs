use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::input_purchase_repository::{
    InputPurchaseFilter, InputPurchaseRepository,
};
use crate::enterprise::entities::input_delivery::{Delivered, Deliveries, InputDelivery};
use crate::enterprise::entities::input_purchase::InputPurchase;

#[async_trait]
impl InputPurchaseRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<InputPurchase>, RepositoryError> {
        Ok(self
            .state()
            .input_purchases
            .iter()
            .find(|purchase| purchase.company_id() == company_id && purchase.id() == id)
            .cloned())
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<InputPurchase>, RepositoryError> {
        let mut purchases: Vec<InputPurchase> = self
            .state()
            .input_purchases
            .iter()
            .filter(|purchase| purchase.company_id() == company_id && ids.contains(&purchase.id()))
            .cloned()
            .collect();
        purchases.sort_by_key(InputPurchase::id);
        Ok(purchases)
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &InputPurchaseFilter,
        page: &PageRequest,
    ) -> Result<Page<InputPurchase>, RepositoryError> {
        let state = self.state();
        let in_barter = |id: Uuid| {
            state
                .contracts
                .iter()
                .any(|contract| contract.barter_purchase_ids().contains(&id))
        };
        let is_pending = |purchase: &InputPurchase| {
            let none = Deliveries::default();
            let deliveries = state.input_deliveries.get(&purchase.id()).unwrap_or(&none);
            matches!(
                Delivered::of(purchase, deliveries).delivery,
                Some(InputDelivery::Awaiting | InputDelivery::Partial)
            )
        };
        let mut purchases: Vec<InputPurchase> = state
            .input_purchases
            .iter()
            .filter(|purchase| purchase.company_id() == company_id)
            .filter(|purchase| {
                filter
                    .supplier_id
                    .is_none_or(|id| purchase.supplier_id() == id)
                    && filter.product_id.is_none_or(|id| {
                        purchase.items().iter().any(|item| item.product_id() == id)
                    })
                    && filter
                        .status
                        .is_none_or(|status| purchase.status() == status)
                    && filter.period.contains(purchase.purchased_on())
                    && filter
                        .in_barter
                        .is_none_or(|wanted| in_barter(purchase.id()) == wanted)
                    && filter
                        .pending_delivery
                        .is_none_or(|wanted| is_pending(purchase) == wanted)
                    && ((filter.alike_supplier_id.is_none() && filter.alike_category_id.is_none())
                        || filter.alike_supplier_id == Some(purchase.supplier_id())
                        || filter.alike_category_id == Some(purchase.category_id()))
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
        drop(state);
        Ok(paginate(purchases, page))
    }

    async fn has_freight(
        &self,
        company_id: Uuid,
        freight_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(self.state().input_purchases.iter().any(|purchase| {
            purchase.company_id() == company_id
                && purchase.freight_id() == Some(freight_id)
                && !purchase.is_undone()
        }))
    }

    async fn has_undone_freight(
        &self,
        company_id: Uuid,
        freight_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(self.state().input_purchases.iter().any(|purchase| {
            purchase.company_id() == company_id
                && purchase.freight_id() == Some(freight_id)
                && purchase.is_undone()
        }))
    }

    async fn barter_contracts(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, RepositoryError> {
        Ok(self
            .state()
            .contracts
            .iter()
            .filter(|contract| contract.company_id() == company_id)
            .flat_map(|contract| {
                contract
                    .barter_purchase_ids()
                    .iter()
                    .filter(|id| ids.contains(id))
                    .map(move |id| (*id, contract.id()))
            })
            .collect())
    }

    async fn deliveries(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Deliveries>, RepositoryError> {
        assert!(!ids.is_empty(), "asked with no purchase that waits");
        let state = self.state();
        Ok(state
            .input_purchases
            .iter()
            .filter(|purchase| purchase.company_id() == company_id && ids.contains(&purchase.id()))
            .filter_map(|purchase| {
                let deliveries = state.input_deliveries.get(&purchase.id())?;
                Some((purchase.id(), deliveries.clone()))
            })
            .collect())
    }
}
