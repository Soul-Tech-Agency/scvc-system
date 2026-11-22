use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeInventory, paginate};
use crate::application::repositories::{StockBalanceFilter, StockBalanceRepository};
use crate::enterprise::entities::StockBalance;

#[async_trait]
impl StockBalanceRepository for FakeInventory {
    async fn list(
        &self,
        company_id: Uuid,
        filter: &StockBalanceFilter,
        page: &PageRequest,
    ) -> Result<Page<StockBalance>, RepositoryError> {
        let state = self.state();
        let mut balances: Vec<StockBalance> = state
            .balances
            .iter()
            .filter(|(a, _)| a.company_id == company_id)
            .filter_map(|(a, b)| {
                let product = state.products.iter().find(|p| p.id() == a.product_id)?;
                let keep = filter.product_id.is_none_or(|p| a.product_id == p)
                    && filter.owner_id.is_none_or(|o| a.owner_id == Some(o))
                    && filter.harvest_id.is_none_or(|h| a.harvest_id == Some(h))
                    && (!filter.own_stock || a.owner_id.is_none())
                    && (!filter.negative || b.quantity < 0)
                    && (filter.include_hidden
                        || (b.quantity != 0
                            && product.deleted_at().is_none()
                            && !state.harvests.iter().any(|x| {
                                Some(x.id()) == a.harvest_id && x.deleted_at().is_some()
                            })))
                    && filter
                        .category
                        .as_deref()
                        .is_none_or(|c| product.category().as_str() == c)
                    && filter
                        .subcategory
                        .as_deref()
                        .is_none_or(|s| product.category().subcategory() == Some(s));
                keep.then(|| StockBalance {
                    company_id: a.company_id,
                    product_id: a.product_id,
                    owner_id: a.owner_id,
                    harvest_id: a.harvest_id,
                    quantity: b.quantity,
                    value: b.value,
                    unit: product.unit(),
                    grain: product.category().is_grain(),
                })
            })
            .collect();
        balances.sort_by_key(|b| (b.product_id, b.owner_id, b.harvest_id));
        Ok(paginate(balances, page))
    }
}
