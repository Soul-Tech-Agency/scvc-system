use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::input_purchase_repository::{
    InputPurchaseFilter, InputPurchaseRepository,
};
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

    async fn list(
        &self,
        company_id: Uuid,
        filter: &InputPurchaseFilter,
        page: &PageRequest,
    ) -> Result<Page<InputPurchase>, RepositoryError> {
        let mut purchases: Vec<InputPurchase> = self
            .state()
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
}
