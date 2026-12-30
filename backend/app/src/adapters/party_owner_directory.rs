use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

/// `finance::OwnerDirectory` over `party` (ADR 0025 Decision 1, Delta 1 M-1): read live at each use.
pub struct PartyOwnerDirectory {
    pool: PgPool,
}

impl PartyOwnerDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn owners(&self, company_id: Uuid) -> Result<HashSet<Uuid>, UseCaseError> {
        Ok(party::find_member_contacts(&self.pool, company_id)
            .await?
            .into_iter()
            .filter(|member| member.owner)
            .map(|member| member.user_id)
            .collect())
    }
}

#[async_trait]
impl finance::OwnerDirectory for PartyOwnerDirectory {
    async fn is_owner(&self, company_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(party::find_membership(&self.pool, company_id, user_id)
            .await?
            .is_some_and(|membership| membership.owner))
    }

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

    async fn share_an_owner(&self, one: Uuid, other: Uuid) -> Result<bool, UseCaseError> {
        if one == other {
            return Ok(false);
        }
        let first = self.owners(one).await?;
        if first.is_empty() {
            return Ok(false);
        }
        Ok(!first.is_disjoint(&self.owners(other).await?))
    }

    async fn company_names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(party::find_companies(&self.pool, ids)
            .await?
            .into_iter()
            .map(|company| (company.id, company.name))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use finance::OwnerDirectory;

    use super::*;
    use crate::adapters::testing::{add_member, company_of, sign_up};

    #[sqlx::test]
    async fn answers_ownership_and_shared_owners_live_from_party(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let grain = company_of(&pool, ana, "11.222.333/0001-81").await;
        let farm = company_of(&pool, ana, "11.222.333/0002-62").await;
        let third = company_of(&pool, carla, "11.444.777/0001-61").await;
        add_member(
            &pool,
            carla,
            third,
            "ana@example.com",
            &["title:read"],
        )
        .await;
        let directory = PartyOwnerDirectory::new(pool.clone());

        assert!(directory.is_owner(farm, ana).await.unwrap());
        assert!(!directory.is_owner(third, ana).await.unwrap());
        assert!(!directory.is_owner(Uuid::now_v7(), ana).await.unwrap());
        for (company_id, permission, allowed) in [
            (farm, "settlement:create", true),
            (third, "title:read", true),
            (third, "settlement:create", false),
            (Uuid::now_v7(), "title:read", false),
        ] {
            assert_eq!(
                directory.allows(company_id, ana, permission).await.unwrap(),
                allowed,
                "{permission}"
            );
        }
        assert!(directory.share_an_owner(grain, farm).await.unwrap());
        assert!(!directory.share_an_owner(grain, third).await.unwrap());
        assert!(!directory.share_an_owner(grain, grain).await.unwrap());
        assert_eq!(
            directory.company_names(&[farm, third]).await.unwrap().len(),
            2
        );

        sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
            .bind(farm)
            .execute(&pool)
            .await
            .unwrap();

        assert!(!directory.share_an_owner(grain, farm).await.unwrap());
        assert!(!directory.is_owner(farm, ana).await.unwrap());
        assert!(
            !directory
                .company_names(&[farm])
                .await
                .unwrap()
                .contains_key(&farm)
        );
    }
}
