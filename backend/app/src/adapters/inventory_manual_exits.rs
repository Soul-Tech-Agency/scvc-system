use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// #150: weighing's view of the exits typed by hand in inventory; `hold` runs on
/// the connection of the mark that asks.
pub struct InventoryManualExits {
    pool: PgPool,
}

impl InventoryManualExits {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn manual_exit(exit: inventory::ManualExitSummary) -> weighing::ManualExit {
    weighing::ManualExit {
        id: exit.id,
        product_id: exit.product_id,
        partner_id: exit.counterparty_id,
        occurred_at: exit.occurred_at,
        quantity_grams: exit.quantity,
    }
}

#[async_trait]
impl weighing::ManualExits for InventoryManualExits {
    async fn find(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        near: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<weighing::ManualExit>, RepositoryError> {
        Ok(
            inventory::find_manual_exits(&self.pool, company_id, product_id, near, limit)
                .await?
                .into_iter()
                .map(manual_exit)
                .collect(),
        )
    }

    async fn find_by_ids(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<weighing::ManualExit>, RepositoryError> {
        Ok(
            inventory::find_manual_exits_by_ids(&self.pool, company_id, ids)
                .await?
                .into_iter()
                .map(manual_exit)
                .collect(),
        )
    }

    async fn hold(
        &self,
        conn: &mut PgConnection,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<weighing::ManualExit>, RepositoryError> {
        Ok(inventory::hold_manual_exit(conn, company_id, id)
            .await?
            .map(manual_exit))
    }
}

#[cfg(test)]
mod tests {
    use weighing::ManualExits;

    use super::*;
    use crate::adapters::weighing_covered_tickets::tests::{manual_exit, migrate};

    #[sqlx::test]
    async fn finds_and_holds_the_manual_exits_of_the_company_only(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let exit_id = manual_exit(&pool, company_id).await;
        let exits = InventoryManualExits::new(pool.clone());
        let mut tx = pool.begin().await.unwrap();

        let held = exits.hold(&mut tx, company_id, exit_id).await.unwrap();
        let elsewhere = exits.hold(&mut tx, Uuid::now_v7(), exit_id).await.unwrap();
        tx.commit().await.unwrap();
        let held = held.unwrap();
        let found = exits
            .find(company_id, held.product_id, held.occurred_at, 10)
            .await
            .unwrap();

        assert_eq!((held.id, held.quantity_grams), (exit_id, 30_000_000));
        assert_eq!(elsewhere, None);
        let by_id = exits.find_by_ids(company_id, &[exit_id]).await.unwrap();
        assert_eq!(by_id, found);
        assert_eq!(found, [held]);
    }
}
