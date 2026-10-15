use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PartyMembershipDirectory {
    pool: PgPool,
}

impl PartyMembershipDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl inventory::MembershipDirectory for PartyMembershipDirectory {
    async fn allows(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        permission: &str,
    ) -> Result<bool, UseCaseError> {
        Ok(party::find_membership(&self.pool, company_id, user_id)
            .await?
            .is_some_and(|membership| {
                membership.owner || membership.permissions.contains(permission)
            }))
    }
}

#[cfg(test)]
mod tests {
    use inventory::MembershipDirectory;

    use super::*;
    use crate::adapters::testing::{add_member, company_of, sign_up};

    #[sqlx::test]
    async fn allows_the_owner_and_a_member_with_the_permission_only(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let bruno = sign_up(&pool, "bruno@example.com", "+5514988888888", "39053344705").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        add_member(
            &pool,
            ana,
            company_id,
            "bruno@example.com",
            &["movement:create"],
        )
        .await;
        add_member(
            &pool,
            ana,
            company_id,
            "carla@example.com",
            &["movement:read"],
        )
        .await;
        let directory = PartyMembershipDirectory::new(pool);

        assert!(
            directory
                .allows(company_id, ana, "movement:create")
                .await
                .unwrap()
        );
        assert!(
            directory
                .allows(company_id, bruno, "movement:create")
                .await
                .unwrap()
        );
        assert!(
            !directory
                .allows(company_id, carla, "movement:create")
                .await
                .unwrap()
        );
        assert!(
            !directory
                .allows(company_id, Uuid::now_v7(), "movement:create")
                .await
                .unwrap()
        );
        assert!(
            !directory
                .allows(Uuid::now_v7(), ana, "movement:create")
                .await
                .unwrap()
        );
    }
}
