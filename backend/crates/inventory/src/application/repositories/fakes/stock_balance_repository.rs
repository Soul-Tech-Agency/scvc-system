use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeInventory, State, paginate};
use crate::application::repositories::{
    GrainStock, StockBalanceFilter, StockBalanceRepository, StockTotals,
};
use crate::enterprise::entities::StockBalance;

fn matching(state: &State, company_id: Uuid, filter: &StockBalanceFilter) -> Vec<StockBalance> {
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
                        && !state
                            .harvests
                            .iter()
                            .any(|x| Some(x.id()) == a.harvest_id && x.deleted_at().is_some())))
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
    balances
}

#[async_trait]
impl StockBalanceRepository for FakeInventory {
    async fn list(
        &self,
        company_id: Uuid,
        filter: &StockBalanceFilter,
        page: &PageRequest,
    ) -> Result<Page<StockBalance>, RepositoryError> {
        Ok(paginate(matching(&self.state(), company_id, filter), page))
    }

    async fn totals(
        &self,
        company_id: Uuid,
        filter: &StockBalanceFilter,
    ) -> Result<StockTotals, RepositoryError> {
        Ok(matching(&self.state(), company_id, filter).iter().fold(
            StockTotals::default(),
            |totals, b| StockTotals {
                quantity: totals.quantity + b.quantity,
                value: totals.value + b.value,
                count: totals.count + 1,
            },
        ))
    }

    async fn summarize_grain(&self, company_id: Uuid) -> Result<Vec<GrainStock>, RepositoryError> {
        let state = self.state();
        let mut products: Vec<GrainStock> = state
            .products
            .iter()
            .filter(|p| {
                p.company_id() == company_id && p.category().is_grain() && p.deleted_at().is_none()
            })
            .map(|p| {
                let mut stock = GrainStock {
                    product_id: p.id(),
                    product_name: p.name().to_string(),
                    total: 0,
                    own: 0,
                    partners: 0,
                    partners_owing: 0,
                };
                for (address, balance) in state
                    .balances
                    .iter()
                    .filter(|(a, _)| a.company_id == company_id && a.product_id == p.id())
                {
                    stock.total += balance.quantity;
                    match address.owner_id {
                        None => stock.own += balance.quantity,
                        Some(_) => {
                            stock.partners += balance.quantity;
                            stock.partners_owing += balance.quantity.min(0);
                        }
                    }
                }
                stock
            })
            .collect();
        products.sort_by(|a, b| {
            (a.product_name.as_str(), a.product_id).cmp(&(b.product_name.as_str(), b.product_id))
        });
        Ok(products)
    }
}
