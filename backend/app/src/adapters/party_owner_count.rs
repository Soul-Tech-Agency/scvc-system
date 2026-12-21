use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

/// `finance::OwnerCount` over `party` (ADR 0045): the live owners of the company, read at each use.
pub struct PartyOwnerCount {
    pool: PgPool,
}

impl PartyOwnerCount {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl finance::OwnerCount for PartyOwnerCount {
    async fn owner_count(&self, company_id: Uuid) -> Result<u32, UseCaseError> {
        Ok(party::count_owners(&self.pool, company_id).await?)
    }
}

#[cfg(test)]
mod tests {
    use finance::OwnerCount;

    use super::*;
    use crate::adapters::testing::{add_member, company_of, sign_up};

    #[sqlx::test]
    async fn counts_the_live_owners_of_the_company_asked_for(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let grain = company_of(&pool, ana, "11.222.333/0001-81").await;
        let third = company_of(&pool, carla, "11.444.777/0001-61").await;
        add_member(&pool, ana, grain, "carla@example.com", &[]).await;
        let count = PartyOwnerCount::new(pool.clone());

        assert_eq!(count.owner_count(grain).await.unwrap(), 1);
        assert_eq!(count.owner_count(third).await.unwrap(), 1);
        assert_eq!(count.owner_count(Uuid::now_v7()).await.unwrap(), 0);

        sqlx::query("UPDATE party.members SET deleted_at = now() WHERE company_id = $1")
            .bind(third)
            .execute(&pool)
            .await
            .unwrap();

        assert_eq!(count.owner_count(third).await.unwrap(), 0);
    }

    #[sqlx::test]
    async fn counts_an_owner_whose_stored_contact_is_invalid(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let grain = company_of(&pool, ana, "11.222.333/0001-81").await;
        sqlx::query("UPDATE party.users SET email = 'invalid', phone = 'invalid' WHERE id = $1")
            .bind(ana)
            .execute(&pool)
            .await
            .unwrap();

        assert_eq!(
            PartyOwnerCount::new(pool).owner_count(grain).await.unwrap(),
            1
        );
    }
}
