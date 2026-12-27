use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct FinancePartnerOpenItems {
    pool: PgPool,
}

impl FinancePartnerOpenItems {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl party::FinanceDirectory for FinancePartnerOpenItems {
    async fn partner_open_items(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<party::PartnerOpenItems, UseCaseError> {
        let open = finance::find_partner_open_items(&self.pool, company_id, partner_id).await?;
        Ok(party::PartnerOpenItems {
            title: open.title,
            contract: open.contract,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sqlx::postgres::PgPoolOptions;

    use super::*;
    use crate::adapters::testing::{company_of, partner_of, purge_partner, sign_up};

    #[sqlx::test]
    async fn a_purge_finishes_when_it_holds_the_only_connection_of_the_main_pool(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        inventory::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        let owner = sign_up(
            &pool,
            "ana@example.com",
            "(14) 99999-0001",
            "529.982.247-25",
        )
        .await;
        let company_id = company_of(&pool, owner, "11.222.333/0001-81").await;
        let partner_id = partner_of(&pool, owner, company_id, "Bruno", "111.444.777-35").await;
        let single = PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect_lazy_with(pool.connect_options().as_ref().clone());

        purge_partner(&single, owner, company_id, partner_id).await;

        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM party.partners WHERE id = $1")
            .bind(partner_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
    }
}
