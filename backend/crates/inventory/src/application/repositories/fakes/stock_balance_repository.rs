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
use crate::enterprise::value_objects::crop::Crop;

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
    async fn partner_grain_by_harvest(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        crop: Crop,
        harvest_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, RepositoryError> {
        let products = self.products.lock().unwrap();
        let mut quantities = HashMap::new();
        for ((company, product_id, owner, harvest_id), (quantity, _)) in
            self.balances.lock().unwrap().iter()
        {
            if let Some(harvest_id) = harvest_id.filter(|id| harvest_ids.contains(id))
                && *company == company_id
                && *owner == Some(owner_id)
                && products
                    .get(product_id)
                    .is_some_and(|product| product.category().grain_crop() == Some(crop))
            {
                *quantities.entry(harvest_id).or_insert(0) += quantity;
            }
        }
        Ok(quantities)
    }
}
