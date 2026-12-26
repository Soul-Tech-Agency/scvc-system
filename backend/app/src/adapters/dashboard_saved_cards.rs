use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

/// `finance::SavedDashboardCards` over `dashboard`, for the company's current members in `party`.
pub struct DashboardSavedCards {
    pool: PgPool,
}

impl DashboardSavedCards {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl finance::SavedDashboardCards for DashboardSavedCards {
    async fn naming(
        &self,
        company_id: Uuid,
        account_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, UseCaseError> {
        let found =
            dashboard::find_cards_naming_accounts(&self.pool, company_id, account_ids).await?;
        let members: HashSet<Uuid> = party::find_current_member_ids(&self.pool, company_id)
            .await?
            .into_iter()
            .collect();
        let mut named = HashMap::new();
        for (user_id, account_id, cards) in found {
            if members.contains(&user_id) {
                *named.entry(account_id).or_default() += cards;
            }
        }
        Ok(named)
    }
}

#[cfg(test)]
mod tests {
    use finance::SavedDashboardCards;

    use super::*;
    use crate::adapters::testing::{company_of, sign_up};

    #[sqlx::test]
    async fn counts_only_the_cards_of_current_members(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        dashboard::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company = company_of(&pool, ana, "11.222.333/0001-81").await;
        let account = Uuid::now_v7();
        for user_id in [ana, Uuid::now_v7()] {
            sqlx::query(
                "INSERT INTO dashboard.dashboards
                   (id, company_id, user_id, version, layout_schema, layout, created_at, updated_at)
                 VALUES ($1, $2, $3, 1, 1, jsonb_build_object('cards', jsonb_build_array(
                   jsonb_build_object('ready', jsonb_build_object('account_id', $4::text)))),
                   now(), now())",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(user_id)
            .bind(account)
            .execute(&pool)
            .await
            .unwrap();
        }

        let named = DashboardSavedCards::new(pool)
            .naming(company, &[account, Uuid::now_v7()])
            .await
            .unwrap();

        assert_eq!(named, HashMap::from([(account, 1)]));
    }
}
