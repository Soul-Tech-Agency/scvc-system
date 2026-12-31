use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

/// ADR 0046 D3.10: inventory's grain-debt view of finance's shareholders, board prices and sale titles.
pub struct FinanceGrainDebtDirectory {
    pool: PgPool,
}

impl FinanceGrainDebtDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl inventory::ShareholderDirectory for FinanceGrainDebtDirectory {
    async fn shareholder_ids(&self, company_id: Uuid) -> Result<HashSet<Uuid>, UseCaseError> {
        Ok(finance::find_shareholder_ids(&self.pool, company_id).await?)
    }
}

#[async_trait]
impl inventory::BoardPriceDirectory for FinanceGrainDebtDirectory {
    async fn in_effect(
        &self,
        company_id: Uuid,
        product_ids: &[Uuid],
        at: DateTime<Utc>,
    ) -> Result<HashMap<Uuid, inventory::BoardPriceInEffect>, UseCaseError> {
        Ok(
            finance::find_board_prices_in_effect(&self.pool, company_id, product_ids, at)
                .await?
                .into_iter()
                .map(|(product_id, price)| {
                    (
                        product_id,
                        inventory::BoardPriceInEffect {
                            board_price_id: price.board_price_id,
                            price_per_sack: price.price_per_sack,
                        },
                    )
                })
                .collect(),
        )
    }
}

#[async_trait]
impl inventory::SaleDirectory for FinanceGrainDebtDirectory {
    async fn titles_by_movement(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, UseCaseError> {
        Ok(finance::find_sale_titles_by_movement(&self.pool, company_id, movement_ids).await?)
    }

    async fn contracts_by_movement(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<inventory::SaleContract>>, UseCaseError> {
        let mut contracts: HashMap<Uuid, Vec<inventory::SaleContract>> = HashMap::new();
        for contract in
            finance::find_sale_contracts_by_movement(&self.pool, company_id, movement_ids).await?
        {
            contracts
                .entry(contract.movement_id)
                .or_default()
                .push(inventory::SaleContract {
                    number: contract.number,
                    harvest_id: contract.harvest_id,
                });
        }
        Ok(contracts)
    }

    async fn sales_moved(
        &self,
        company_id: Uuid,
        harvest_ids: &[Uuid],
        moved: &[(Uuid, Option<Uuid>)],
    ) -> Result<HashMap<(Uuid, Uuid), inventory::MovedSales>, UseCaseError> {
        Ok(
            finance::find_results_with_sales_moved(&self.pool, company_id, harvest_ids, moved)
                .await?
                .into_iter()
                .map(|(place, sales)| {
                    (
                        place,
                        inventory::MovedSales {
                            sold_before: sales.sold_before,
                            sold_after: sales.sold_after,
                            gross_result_before: sales.gross_result_before,
                            gross_result_after: sales.gross_result_after,
                        },
                    )
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use inventory::{BoardPriceDirectory, SaleDirectory, ShareholderDirectory};

    use super::*;

    #[sqlx::test]
    async fn the_shareholders_are_only_those_of_the_company_it_receives(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
        let (shareholder, foreign) = (Uuid::now_v7(), Uuid::now_v7());
        for (company, partner) in [(company_id, shareholder), (other_company, foreign)] {
            sqlx::query(
                "INSERT INTO finance.settings_shareholders (company_id, partner_id) VALUES ($1, $2)",
            )
            .bind(company)
            .bind(partner)
            .execute(&pool)
            .await
            .unwrap();
        }

        let ids = FinanceGrainDebtDirectory::new(pool)
            .shareholder_ids(company_id)
            .await
            .unwrap();

        assert_eq!(ids, HashSet::from([shareholder]));
    }

    #[sqlx::test]
    async fn no_board_price_and_no_sale_title_answer_empty_maps(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let directory = FinanceGrainDebtDirectory::new(pool);
        let company_id = Uuid::now_v7();

        assert!(
            directory
                .in_effect(company_id, &[Uuid::now_v7()], Utc::now())
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            directory
                .titles_by_movement(company_id, &[Uuid::now_v7()])
                .await
                .unwrap()
                .is_empty()
        );
    }

    async fn seed_board_price_and_sale_title(pool: &PgPool, company_id: Uuid) -> (Uuid, Uuid) {
        let (product_id, movement_id, sale_id, category_id) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        sqlx::query(
            "INSERT INTO finance.board_prices (id, company_id, product_id, effective_at, price_per_sack, created_at)
             VALUES ($1, $2, $3, now() - interval '1 day', 12500, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(product_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.sales
               (id, company_id, movement_id, movement_kind, buyer_id, product_id, quantity,
                sold_on, occurred_at, status, created_at)
             VALUES ($1, $2, $3, 'exit', $4, $5, 60000, CURRENT_DATE, now(), 'pending', now())",
        )
        .bind(sale_id)
        .bind(company_id)
        .bind(movement_id)
        .bind(Uuid::now_v7())
        .bind(product_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ($1, $2, 'Vendas', 'income', now())",
        )
        .bind(category_id)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, origin_id, created_at)
             VALUES ($1, $2, 'receivable', $3, 'Venda', $4, 'sale', $5, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(category_id)
        .bind(sale_id)
        .execute(pool)
        .await
        .unwrap();
        (product_id, movement_id)
    }

    #[sqlx::test]
    async fn another_company_board_price_and_sale_title_answer_empty_maps(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
        let (product_id, movement_id) = seed_board_price_and_sale_title(&pool, other_company).await;
        let directory = FinanceGrainDebtDirectory::new(pool);

        assert_eq!(
            directory
                .in_effect(other_company, &[product_id], Utc::now())
                .await
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            directory
                .titles_by_movement(other_company, &[movement_id])
                .await
                .unwrap()
                .len(),
            1
        );
        assert!(
            directory
                .in_effect(company_id, &[product_id], Utc::now())
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            directory
                .titles_by_movement(company_id, &[movement_id])
                .await
                .unwrap()
                .is_empty()
        );
    }

    async fn sale(pool: &PgPool, company_id: Uuid, status: &str) -> (Uuid, Uuid) {
        let (sale_id, movement_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO finance.sales
               (id, company_id, movement_id, movement_kind, buyer_id, product_id, quantity,
                sold_on, occurred_at, status, created_at)
             VALUES ($1, $2, $3, 'exit', $1, $1, 60000, CURRENT_DATE, now(), $4, now())",
        )
        .bind(sale_id)
        .bind(company_id)
        .bind(movement_id)
        .bind(status)
        .execute(pool)
        .await
        .unwrap();
        (sale_id, movement_id)
    }

    /// The harvest of a new contract the sale delivers 30 kg to, or delivered until a correction.
    async fn in_contract(
        pool: &PgPool,
        (company_id, sale_id): (Uuid, Uuid),
        (position, number): (i16, Option<&str>),
        ended: bool,
    ) -> Uuid {
        let (contract_id, harvest_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO finance.contracts
               (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
                payment_modality, delivery_from, delivery_until, created_at, number)
             VALUES ($1, $2, 'sale', $1, $1, $3, 60000, 'to_be_fixed', 'on_delivery',
                     '2026-01-01', '2026-12-31', now(), $4)",
        )
        .bind(contract_id)
        .bind(company_id)
        .bind(harvest_id)
        .bind(number)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.sale_allocations
               (id, company_id, sale_id, contract_id, quantity, position, created_at, ended_at,
                end_reason)
             VALUES ($1, $2, $3, $4, 30000, $5, now(), CASE WHEN $6 THEN now() END,
                     CASE WHEN $6 THEN 'corrected' END)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(sale_id)
        .bind(contract_id)
        .bind(position)
        .bind(ended)
        .execute(pool)
        .await
        .unwrap();
        harvest_id
    }

    #[sqlx::test]
    async fn the_contracts_are_the_ones_the_sale_in_force_delivers_to_in_their_order(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
        let (sold, movement) = sale(&pool, company_id, "pending").await;
        let (canceled, of_canceled) = sale(&pool, company_id, "canceled").await;
        let (_, without_any) = sale(&pool, company_id, "pending").await;
        let (foreign, of_foreign) = sale(&pool, other_company, "pending").await;
        let second = in_contract(&pool, (company_id, sold), (2, None), false).await;
        let first = in_contract(&pool, (company_id, sold), (1, Some("901/2026")), false).await;
        in_contract(&pool, (company_id, sold), (1, Some("800/2026")), true).await;
        in_contract(&pool, (company_id, canceled), (1, Some("902/2026")), false).await;
        in_contract(&pool, (other_company, foreign), (1, None), false).await;

        let contracts = FinanceGrainDebtDirectory::new(pool)
            .contracts_by_movement(
                company_id,
                &[movement, of_canceled, without_any, of_foreign],
            )
            .await
            .unwrap();

        let contract = |number: Option<&str>, harvest_id| inventory::SaleContract {
            number: number.map(str::to_string),
            harvest_id,
        };
        assert_eq!(
            contracts,
            HashMap::from([(
                movement,
                vec![contract(Some("901/2026"), first), contract(None, second)]
            )])
        );
    }
}
