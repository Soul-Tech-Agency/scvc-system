use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

/// ADR 0049 D8: weighing's view of the harvests with a closing in force, from
/// inventory's harvests and finance's closings.
pub struct InventoryFinanceClosedHarvests {
    pool: PgPool,
}

impl InventoryFinanceClosedHarvests {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl weighing::ClosedHarvests for InventoryFinanceClosedHarvests {
    async fn closed(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        on: NaiveDate,
    ) -> Result<Option<weighing::HarvestRef>, UseCaseError> {
        let candidates = match harvest_id {
            Some(id) => inventory::find_harvests(&self.pool, company_id, &[id]).await?,
            None => inventory::find_harvests_on(&self.pool, company_id, product_id, on).await?,
        };
        if candidates.is_empty() {
            return Ok(None);
        }
        let ids: Vec<Uuid> = candidates.iter().map(|harvest| harvest.id).collect();
        let in_force =
            finance::find_harvests_with_closing_in_force(&self.pool, company_id, &ids).await?;
        Ok(candidates
            .into_iter()
            .find(|harvest| in_force.contains(&harvest.id))
            .map(|harvest| weighing::HarvestRef {
                id: harvest.id,
                name: harvest.name,
            }))
    }

    async fn counting(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Option<weighing::HarvestRef>, UseCaseError> {
        let ids = finance::find_harvests_counting_ticket(&self.pool, company_id, ticket_id).await?;
        if ids.is_empty() {
            return Ok(None);
        }
        Ok(inventory::find_harvests(&self.pool, company_id, &ids)
            .await?
            .into_iter()
            .next()
            .map(|harvest| weighing::HarvestRef {
                id: harvest.id,
                name: harvest.name,
            }))
    }
}

#[cfg(test)]
mod tests {
    use weighing::ClosedHarvests;

    use super::*;
    use crate::adapters::testing::{harvest_of, product_of};

    async fn close(pool: &PgPool, company_id: Uuid, harvest_id: Uuid, reopened: bool) {
        sqlx::query(
            "INSERT INTO finance.harvest_closings
               (id, company_id, harvest_id, closed_at, closed_by, partial, reopened_at, reopened_by, reopen_reason)
             VALUES ($1, $2, $3, now(), $4, false,
                     CASE WHEN $5 THEN now() END, CASE WHEN $5 THEN $4 END, CASE WHEN $5 THEN 'Ajuste' END)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(harvest_id)
        .bind(Uuid::now_v7())
        .bind(reopened)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn soybean(pool: &PgPool, company_id: Uuid) -> Uuid {
        product_of(
            pool,
            company_id,
            "Soja",
            "grain",
            Some("soybean"),
            "kilogram",
        )
        .await
    }

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 1, 10).unwrap()
    }

    #[sqlx::test]
    async fn the_closed_harvest_of_the_product_on_that_day_is_found(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let product_id = soybean(&pool, company_id).await;
        let harvest_id = harvest_of(&pool, company_id, "Soja 2025/26", "soybean").await;
        close(&pool, company_id, harvest_id, false).await;

        let found = InventoryFinanceClosedHarvests::new(pool)
            .closed(company_id, product_id, None, day())
            .await
            .unwrap();

        assert_eq!(
            found,
            Some(weighing::HarvestRef {
                id: harvest_id,
                name: "Soja 2025/26".to_string(),
            })
        );
    }

    #[sqlx::test]
    async fn a_ticket_is_counted_only_by_a_closing_in_force_of_its_company(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let ticket_id = Uuid::now_v7();
        let harvest_id = harvest_of(&pool, company_id, "Milho 2025/26", "corn").await;
        close(&pool, company_id, harvest_id, false).await;
        sqlx::query(
            "INSERT INTO finance.harvest_closing_tickets
               (closing_id, ticket_id, product_id, quantity, second_weighing_at)
             SELECT id, $1, $2, 1000, now() FROM finance.harvest_closings",
        )
        .bind(ticket_id)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let harvests = InventoryFinanceClosedHarvests::new(pool.clone());

        let found = harvests.counting(company_id, ticket_id).await.unwrap();
        assert_eq!(
            found,
            Some(weighing::HarvestRef {
                id: harvest_id,
                name: "Milho 2025/26".to_string(),
            })
        );
        for (company, ticket) in [(company_id, Uuid::now_v7()), (Uuid::now_v7(), ticket_id)] {
            assert_eq!(harvests.counting(company, ticket).await.unwrap(), None);
        }

        sqlx::query(
            "UPDATE finance.harvest_closings
             SET reopened_at = now(), reopened_by = $1, reopen_reason = 'Ajuste da safra'",
        )
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            harvests.counting(company_id, ticket_id).await.unwrap(),
            None
        );
    }

    #[sqlx::test]
    async fn closing_again_without_the_ticket_no_longer_counts_it(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let ticket_id = Uuid::now_v7();
        let harvest_id = harvest_of(&pool, company_id, "Milho 2025/26", "corn").await;
        close(&pool, company_id, harvest_id, true).await;
        sqlx::query(
            "INSERT INTO finance.harvest_closing_tickets
               (closing_id, ticket_id, product_id, quantity, second_weighing_at)
             SELECT id, $1, $2, 1000, now() FROM finance.harvest_closings",
        )
        .bind(ticket_id)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        close(&pool, company_id, harvest_id, false).await;

        let found = InventoryFinanceClosedHarvests::new(pool)
            .counting(company_id, ticket_id)
            .await
            .unwrap();

        assert_eq!(found, None);
    }

    #[sqlx::test]
    async fn an_open_or_reopened_harvest_is_not_closed(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let product_id = soybean(&pool, company_id).await;
        let open = harvest_of(&pool, company_id, "Soja 2025/26", "soybean").await;
        let reopened = harvest_of(&pool, company_id, "Milho 2025/26", "corn").await;
        close(&pool, company_id, reopened, true).await;
        let harvests = InventoryFinanceClosedHarvests::new(pool);

        assert_eq!(
            harvests
                .closed(company_id, product_id, None, day())
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            harvests
                .closed(company_id, product_id, Some(open), day())
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            harvests
                .closed(company_id, product_id, Some(reopened), day())
                .await
                .unwrap(),
            None
        );
    }

    #[sqlx::test]
    async fn a_closed_then_reopened_harvest_of_the_day_is_not_closed(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let product_id = soybean(&pool, company_id).await;
        let harvest_id = harvest_of(&pool, company_id, "Soja 2025/26", "soybean").await;
        close(&pool, company_id, harvest_id, true).await;

        let found = InventoryFinanceClosedHarvests::new(pool)
            .closed(company_id, product_id, None, day())
            .await
            .unwrap();

        assert_eq!(found, None);
    }

    #[sqlx::test]
    async fn a_chosen_harvest_is_closed_whatever_the_day(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let product_id = soybean(&pool, company_id).await;
        let harvest_id = harvest_of(&pool, company_id, "Soja 2025/26", "soybean").await;
        close(&pool, company_id, harvest_id, false).await;
        let outside = NaiveDate::from_ymd_opt(2027, 1, 10).unwrap();

        let found = InventoryFinanceClosedHarvests::new(pool)
            .closed(company_id, product_id, Some(harvest_id), outside)
            .await
            .unwrap();

        assert_eq!(found.map(|harvest| harvest.id), Some(harvest_id));
    }

    #[sqlx::test]
    async fn another_company_s_closing_or_harvest_never_counts(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let other_id = Uuid::now_v7();
        let product_id = soybean(&pool, company_id).await;
        let own = harvest_of(&pool, company_id, "Soja 2025/26", "soybean").await;
        let other = harvest_of(&pool, other_id, "Soja 2025/26", "soybean").await;
        close(&pool, other_id, own, false).await;
        close(&pool, other_id, other, false).await;
        let harvests = InventoryFinanceClosedHarvests::new(pool);

        assert_eq!(
            harvests
                .closed(company_id, product_id, None, day())
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            harvests
                .closed(company_id, product_id, Some(other), day())
                .await
                .unwrap(),
            None
        );
    }
}
