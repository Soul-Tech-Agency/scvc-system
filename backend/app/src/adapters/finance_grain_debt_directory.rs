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
}
