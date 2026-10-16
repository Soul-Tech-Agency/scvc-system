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
        let balances = inventory::find_balances(&self.pool, company_id, &[key]).await?;
        Ok(balances.get(&key).copied().unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use finance::StockDirectory;

    use super::*;

    async fn balance(
        pool: &PgPool,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        quantity: i64,
    ) {
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, NULL, $4, 0)",
        )
        .bind(company_id)
        .bind(product_id)
        .bind(owner_id)
        .bind(quantity)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test]
    async fn gives_the_quantity_of_the_balance_or_zero(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let (company_id, product_id, producer) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        balance(&pool, company_id, product_id, None, 18_000_000).await;
        balance(&pool, company_id, product_id, Some(producer), 5_000).await;
        let directory = InventoryStockDirectory::new(pool);

        assert_eq!(
            directory
                .quantity(company_id, product_id, None, None)
                .await
                .unwrap(),
            18_000_000
        );
        assert_eq!(
            directory
                .quantity(company_id, product_id, Some(producer), None)
                .await
                .unwrap(),
            5_000
        );
        assert_eq!(
            directory
                .quantity(company_id, product_id, None, Some(Uuid::now_v7()))
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            directory
                .quantity(Uuid::now_v7(), product_id, None, None)
                .await
                .unwrap(),
            0
        );
    }
}
