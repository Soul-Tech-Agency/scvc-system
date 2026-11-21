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

#[async_trait]
impl finance::StockDirectory for InventoryStockDirectory {
    async fn quantity(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
    ) -> Result<i64, UseCaseError> {
        let key = inventory::BalanceKey {
            product_id,
            owner_id,
            harvest_id,
        };
        Ok(inventory::find_balances(&self.pool, company_id, &[key])
            .await?
            .get(&key)
            .copied()
            .unwrap_or(0))
    }
}
