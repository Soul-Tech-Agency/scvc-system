use std::collections::HashMap;

use async_trait::async_trait;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::movement_repository::{BalanceKey, FakeMovementRepository};
use super::paginate;
use crate::application::repositories::traits::stock_balance_repository::{
    SeenBalance, StockBalanceFilter, StockBalanceRepository,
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
        let dismissed = self.dismissed.lock().unwrap().clone();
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
                        && (owner_id.is_none() && *quantity < 0
                            || harvest_id.is_none_or(|id| !filter.without_harvests.contains(&id)))
                        && filter.not_dismissed_by.is_none_or(|user_id| {
                            !dismissed
                                .get(&(user_id, (*company, *product_id, *owner_id, *harvest_id)))
                                .is_some_and(|hidden| *quantity > 2 * hidden)
                        })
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

    async fn dismiss_negative(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        without_harvests: &[Uuid],
        seen: &[SeenBalance],
        action: ActionPerformed,
    ) -> Result<i64, RepositoryError> {
        let mut dismissed = self.dismissed.lock().unwrap();
        let balances = self.balances.lock().unwrap();
        let hidden: Vec<((Uuid, BalanceKey), i64)> = seen
            .iter()
            .filter(|seen| {
                seen.owner_id.is_none()
                    || seen
                        .harvest_id
                        .is_none_or(|id| !without_harvests.contains(&id))
            })
            .filter_map(|seen| {
                let key = (company_id, seen.product_id, seen.owner_id, seen.harvest_id);
                let quantity = balances.get(&key)?.0;
                let hides = dismissed
                    .get(&(user_id, key))
                    .is_some_and(|hidden| quantity > 2 * hidden);
                (quantity < 0 && !hides).then(|| ((user_id, key), quantity.max(seen.quantity)))
            })
            .collect();
        let found = hidden.len() as i64;
        if found == 0 {
            return Ok(0);
        }
        dismissed.extend(hidden);
        self.actions
            .lock()
            .unwrap()
            .push(action.after(json!({ "balances": found })));
        Ok(found)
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
