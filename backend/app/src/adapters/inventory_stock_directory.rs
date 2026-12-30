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

    async fn grain_balances(
        &self,
        company_id: Uuid,
        harvest_id: Option<Uuid>,
    ) -> Result<Vec<finance::GrainBalance>, UseCaseError> {
        Ok(
            inventory::find_grain_balances(&self.pool, company_id, harvest_id)
                .await?
                .into_iter()
                .map(|balance| finance::GrainBalance {
                    product_id: balance.product_id,
                    owner_id: balance.owner_id,
                    harvest_id: balance.harvest_id,
                    quantity: balance.quantity,
                })
                .collect(),
        )
    }

    async fn negative_grain_balances(
        &self,
        company_id: Uuid,
        owner_ids: &[Uuid],
    ) -> Result<Vec<finance::GrainBalance>, UseCaseError> {
        Ok(
            inventory::find_negative_grain_balances(&self.pool, company_id, owner_ids)
                .await?
                .into_iter()
                .map(|balance| finance::GrainBalance {
                    product_id: balance.product_id,
                    owner_id: balance.owner_id,
                    harvest_id: balance.harvest_id,
                    quantity: balance.quantity,
                })
                .collect(),
        )
    }

    /// A movement may carry balance changes of more than one company, and finance asks about the
    /// movement id of a withdrawal it already holds for its own company, so the reversal is looked
    /// up by that id alone (a reversal has the reversed movement's id as `origin_id`, unique). It
    /// answers a boolean for an id the caller already has: nothing of another company leaks.
    async fn is_reversed(
        &self,
        _company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let reversed = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM inventory.movements
                            WHERE origin = 'reversal' AND origin_id = $1)",
        )
        .bind(movement_id)
        .fetch_one(&self.pool)
        .await
        .map_err(shared_kernel::RepositoryError::from)?;
        Ok(reversed)
    }
}

#[async_trait]
impl party::StockDirectory for InventoryStockDirectory {
    async fn has_partner_balance(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        Ok(inventory::has_partner_balance(&self.pool, company_id, partner_id).await?)
    }
}

#[async_trait]
impl farming::StockDirectory for InventoryStockDirectory {
    async fn quantity(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
    ) -> Result<i64, UseCaseError> {
        finance::StockDirectory::quantity(self, company_id, product_id, owner_id, harvest_id).await
    }

    async fn used_outside_fields(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<i64, UseCaseError> {
        Ok(inventory::find_used_outside_fields(&self.pool, company_id, harvest_id).await?)
    }
}

#[cfg(test)]
mod tests {
    use finance::StockDirectory;

    use super::*;
    use crate::adapters::testing::product_of;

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

    async fn movement(
        pool: &PgPool,
        company_id: Uuid,
        kind: &str,
        origin: &str,
        origin_id: Option<Uuid>,
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, origin_id, occurred_at, created_at)
             VALUES ($1, $2, $3, $4, $5, now(), now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(kind)
        .bind(origin)
        .bind(origin_id)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test]
    async fn a_movement_is_reversed_only_once_a_reversal_names_it(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let exit = movement(&pool, company_id, "exit", "ticket", Some(Uuid::now_v7())).await;
        let other = movement(&pool, company_id, "exit", "ticket", Some(Uuid::now_v7())).await;
        let directory = InventoryStockDirectory::new(pool.clone());
        assert!(!directory.is_reversed(company_id, exit).await.unwrap());

        movement(&pool, company_id, "reversal", "reversal", Some(exit)).await;

        assert!(directory.is_reversed(company_id, exit).await.unwrap());
        assert!(!directory.is_reversed(company_id, other).await.unwrap());
        assert!(
            !directory
                .is_reversed(company_id, Uuid::now_v7())
                .await
                .unwrap()
        );
        // A movement may carry another company's lines: that company asking still sees it.
        assert!(directory.is_reversed(Uuid::now_v7(), exit).await.unwrap());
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

    #[sqlx::test]
    async fn farming_gets_the_farms_own_balance_of_its_company_only(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let (company_id, product_id) = (Uuid::now_v7(), Uuid::now_v7());
        balance(&pool, company_id, product_id, None, 30_000).await;
        let directory = InventoryStockDirectory::new(pool);

        let mine =
            farming::StockDirectory::quantity(&directory, company_id, product_id, None, None)
                .await
                .unwrap();
        let theirs =
            farming::StockDirectory::quantity(&directory, Uuid::now_v7(), product_id, None, None)
                .await
                .unwrap();

        assert_eq!((mine, theirs), (30_000, 0));
    }

    #[sqlx::test]
    async fn gives_a_producers_negative_grain_balance_and_skips_zero(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let (company_id, owing, settled) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let soybean = product_of(
            &pool,
            company_id,
            "Soja",
            "grain",
            Some("soybean"),
            "kilogram",
        )
        .await;
        balance(&pool, company_id, soybean, None, 9_000).await;
        balance(&pool, company_id, soybean, Some(owing), -3_000).await;
        balance(&pool, company_id, soybean, Some(settled), 0).await;
        let directory = InventoryStockDirectory::new(pool);

        let balances = directory.grain_balances(company_id, None).await.unwrap();
        let owing_quantity = directory
            .quantity(company_id, soybean, Some(owing), None)
            .await
            .unwrap();

        assert_eq!(
            balances,
            vec![
                finance::GrainBalance {
                    product_id: soybean,
                    owner_id: None,
                    harvest_id: None,
                    quantity: 9_000,
                },
                finance::GrainBalance {
                    product_id: soybean,
                    owner_id: Some(owing),
                    harvest_id: None,
                    quantity: -3_000,
                },
            ]
        );
        assert_eq!(owing_quantity, -3_000);
    }

    #[sqlx::test]
    async fn gives_the_negative_grain_balances_of_the_owners_asked(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let (company_id, magno, joao) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let corn = product_of(
            &pool,
            company_id,
            "Milho",
            "grain",
            Some("corn"),
            "kilogram",
        )
        .await;
        balance(&pool, company_id, corn, Some(magno), -180_000).await;
        balance(&pool, company_id, corn, Some(joao), -3_000).await;
        balance(&pool, company_id, corn, None, 9_000).await;
        let directory = InventoryStockDirectory::new(pool);

        assert_eq!(
            directory
                .negative_grain_balances(company_id, &[magno])
                .await
                .unwrap(),
            vec![finance::GrainBalance {
                product_id: corn,
                owner_id: Some(magno),
                harvest_id: None,
                quantity: -180_000,
            }]
        );
        assert!(
            directory
                .negative_grain_balances(Uuid::now_v7(), &[magno])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test]
    async fn gives_only_the_grain_balances_of_the_company(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let (company_id, other_company, producer) =
            (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let soybean = product_of(
            &pool,
            company_id,
            "Soja",
            "grain",
            Some("soybean"),
            "kilogram",
        )
        .await;
        let foreign = product_of(
            &pool,
            other_company,
            "Milho",
            "grain",
            Some("corn"),
            "kilogram",
        )
        .await;
        balance(&pool, company_id, soybean, Some(producer), 5_000).await;
        balance(&pool, other_company, foreign, Some(producer), 9_000).await;
        let directory = InventoryStockDirectory::new(pool);

        assert_eq!(
            directory.grain_balances(company_id, None).await.unwrap(),
            vec![finance::GrainBalance {
                product_id: soybean,
                owner_id: Some(producer),
                harvest_id: None,
                quantity: 5_000,
            }]
        );
        assert!(
            directory
                .grain_balances(Uuid::now_v7(), None)
                .await
                .unwrap()
                .is_empty()
        );
    }
}
