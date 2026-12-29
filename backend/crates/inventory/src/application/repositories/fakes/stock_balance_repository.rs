use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::movement_repository::{BalanceKey, FakeMovementRepository};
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
                        && harvest_id.is_none_or(|id| !filter.without_harvests.contains(&id))
                        && filter.not_dismissed_by.is_none_or(|user_id| {
                            !dismissed.contains(&(
                                user_id,
                                (*company, *product_id, *owner_id, *harvest_id),
                            ))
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
        expected: i64,
        action: &ActionPerformed,
    ) -> Result<i64, RepositoryError> {
        let mut dismissed = self.dismissed.lock().unwrap();
        let keys: Vec<BalanceKey> = self
            .balances
            .lock()
            .unwrap()
            .iter()
            .filter(|(key, (quantity, _))| {
                key.0 == company_id
                    && *quantity < 0
                    && key.3.is_none_or(|id| !without_harvests.contains(&id))
                    && !dismissed.contains(&(user_id, **key))
            })
            .map(|(key, _)| *key)
            .collect();
        let found = keys.len() as i64;
        if found == 0 {
            return Ok(0);
        }
        if found != expected {
            return Err(RepositoryError::Conflict(
                "inventory.stock_balances".to_string(),
            ));
        }
        dismissed.extend(keys.into_iter().map(|key| (user_id, key)));
        self.actions.lock().unwrap().push(action.clone());
        Ok(found)
    }
}
