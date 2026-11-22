use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct InventoryStockDirectory {
    pool: PgPool,
}

impl InventoryStockDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn balance_key(
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
) -> inventory::BalanceKey {
    inventory::BalanceKey {
        product_id,
        owner_id,
        harvest_id,
    }
}

fn quantity_of(balances: &HashMap<inventory::BalanceKey, i64>, key: &inventory::BalanceKey) -> i64 {
    balances.get(key).copied().unwrap_or(0)
}

#[async_trait]
impl finance::StockDirectory for InventoryStockDirectory {
    async fn quantity(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
    ) -> Result<i64, UseCaseError> {
        let key = balance_key(product_id, owner_id, harvest_id);
        let balances = inventory::find_balances(&self.pool, company_id, &[key]).await?;
        Ok(quantity_of(&balances, &key))
    }
}

#[async_trait]
impl party::StockDirectory for InventoryStockDirectory {
    async fn owner_has_stock(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        Ok(inventory::owner_has_stock(&self.pool, company_id, partner_id).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_asked_for_is_the_one_read_back() {
        let product_id = Uuid::now_v7();
        let harvest_id = Uuid::now_v7();
        let key = balance_key(product_id, None, Some(harvest_id));
        let other = balance_key(product_id, None, None);
        let balances = HashMap::from([(key, 1500), (other, 900)]);

        assert_eq!(
            key,
            inventory::BalanceKey {
                product_id,
                owner_id: None,
                harvest_id: Some(harvest_id),
            }
        );
        assert_eq!(quantity_of(&balances, &key), 1500);
    }

    #[test]
    fn a_key_without_balance_has_zero() {
        let key = balance_key(Uuid::now_v7(), Some(Uuid::now_v7()), None);

        assert_eq!(quantity_of(&HashMap::new(), &key), 0);
    }
}
