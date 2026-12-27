use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::movement_repository::FakeMovementRepository;
use super::paginate;
use crate::application::repositories::traits::stock_balance_repository::{
    StockBalanceFilter, StockBalanceRepository,
};
use crate::enterprise::entities::stock_balance::{StockBalance, StockBalanceRecord};

#[async_trait]
impl StockBalanceRepository for FakeMovementRepository {
    async fn list(
        &self,
        company_id: Uuid,
        filter: &StockBalanceFilter,
        page: &PageRequest,
    ) -> Result<Page<StockBalance>, RepositoryError> {
        let products = self.products.lock().unwrap().clone();
        let mut balances: Vec<_> = self
            .balances
            .lock()
            .unwrap()
            .iter()
            .map(|(key, value)| (*key, *value))
            .filter(
                |((company, product_id, owner_id, harvest_id), (quantity, _))| {
                    let product = products.get(product_id);
                    *company == company_id
                        && filter.product_id.is_none_or(|id| id == *product_id)
                        && filter.owner.matches(*owner_id)
                        && filter.harvest.matches(*harvest_id)
                        && filter.category.as_deref().is_none_or(|category| {
                            product.is_some_and(|product| product.category().category() == category)
                        })
                        && filter.subcategory.as_deref().is_none_or(|subcategory| {
                            product.is_some_and(|product| {
                                product.category().subcategory() == Some(subcategory)
                            })
                        })
                        && (filter.include_zero || *quantity != 0)
                        && (!filter.negative || *quantity < 0)
                        && harvest_id.is_none_or(|id| !filter.without_harvests.contains(&id))
                },
            )
            .collect();
        balances.sort_by_key(|(key, _)| *key);

        Ok(paginate(
            balances
                .into_iter()
                .map(
                    |((company_id, product_id, owner_id, harvest_id), (quantity, value))| {
                        StockBalance::restore(StockBalanceRecord {
                            company_id,
                            product_id,
                            owner_id,
                            harvest_id,
                            quantity,
                            value,
                        })
                        .unwrap()
                    },
                )
                .collect(),
            page,
        ))
    }

    async fn quantities_by_harvest(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
    ) -> Result<HashMap<Option<Uuid>, i64>, RepositoryError> {
        Ok(self
            .balances
            .lock()
            .unwrap()
            .iter()
            .filter(|((company, product, owner, _), _)| {
                *company == company_id && *product == product_id && *owner == owner_id
            })
            .map(|((_, _, _, harvest_id), (quantity, _))| (*harvest_id, *quantity))
            .collect())
    }
}
