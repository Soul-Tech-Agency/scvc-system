use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::DryingCostItemRepository;
use crate::enterprise::entities::drying_cost_items::{DryingCostItem, DryingCostItems};

pub struct PgDryingCostItemRepository {
    pool: PgPool,
}

impl PgDryingCostItemRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DryingCostItemRepository for PgDryingCostItemRepository {
    async fn find(&self, company_id: Uuid) -> Result<DryingCostItems, RepositoryError> {
        let rows: Vec<(Uuid, i16)> = sqlx::query_as(
            "SELECT category_id, share FROM drying.cost_items
             WHERE company_id = $1
             ORDER BY position",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(DryingCostItems::restore(
            company_id,
            rows.into_iter()
                .map(|(category_id, share)| DryingCostItem { category_id, share })
                .collect(),
        ))
    }

    async fn replace(
        &self,
        items: &DryingCostItems,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('drying.cost_items:' || $1::text, 0))",
        )
        .bind(items.company_id())
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM drying.cost_items WHERE company_id = $1")
            .bind(items.company_id())
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO drying.cost_items (company_id, category_id, share, position)
             SELECT $1, c.category_id, c.share, (c.position - 1)::smallint
             FROM UNNEST($2::uuid[], $3::smallint[]) WITH ORDINALITY AS c (category_id, share, position)",
        )
        .bind(items.company_id())
        .bind(items.category_ids())
        .bind(items.items().iter().map(|item| item.share).collect::<Vec<_>>())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;

    use super::*;
    use crate::infra::database::testing::{actions, migrate};

    fn action(company_id: Uuid) -> ActionPerformed {
        ActionPerformed::new(
            &Caller::system(None),
            "drying.cost_items.update",
            "drying_cost_items",
            company_id,
        )
    }

    #[sqlx::test(migrations = false)]
    async fn replaces_the_list_whole_keeping_its_order_and_other_companies(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgDryingCostItemRepository::new(pool.clone());
        let (company, other) = (Uuid::now_v7(), Uuid::now_v7());
        let (lenha, energia, agua) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let first = DryingCostItems::new(company, &[(lenha, 100), (energia, 80)]).unwrap();
        let second = DryingCostItems::new(company, &[(agua, 100), (lenha, 50)]).unwrap();
        let theirs = DryingCostItems::new(other, &[(lenha, 10)]).unwrap();

        assert!(repository.find(company).await.unwrap().items().is_empty());
        repository.replace(&first, &action(company)).await.unwrap();
        repository.replace(&theirs, &action(other)).await.unwrap();
        assert_eq!(repository.find(company).await.unwrap(), first);
        repository.replace(&second, &action(company)).await.unwrap();

        assert_eq!(repository.find(company).await.unwrap(), second);
        assert_eq!(repository.find(other).await.unwrap(), theirs);
        assert_eq!(actions(&pool, "drying.cost_items.update").await.len(), 3);
        let empty = DryingCostItems::new(company, &[]).unwrap();
        repository.replace(&empty, &action(company)).await.unwrap();
        assert!(repository.find(company).await.unwrap().items().is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn two_replacements_at_the_same_time_leave_one_whole_list(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let lists: Vec<DryingCostItems> = (0..2)
            .map(|_| {
                let ids: Vec<(Uuid, i32)> = (0..20).map(|_| (Uuid::now_v7(), 10)).collect();
                DryingCostItems::new(company, &ids).unwrap()
            })
            .collect();

        let (left_repository, right_repository) = (
            PgDryingCostItemRepository::new(pool.clone()),
            PgDryingCostItemRepository::new(pool.clone()),
        );
        let (left_action, right_action) = (action(company), action(company));
        let (left, right) = tokio::join!(
            left_repository.replace(&lists[0], &left_action),
            right_repository.replace(&lists[1], &right_action),
        );
        left.unwrap();
        right.unwrap();

        let stored = PgDryingCostItemRepository::new(pool.clone())
            .find(company)
            .await
            .unwrap();
        assert!(stored == lists[0] || stored == lists[1]);
    }

    #[sqlx::test(migrations = false)]
    async fn the_schema_refuses_a_share_outside_1_to_100_and_a_category_twice(pool: PgPool) {
        migrate(&pool).await;
        let (company, category) = (Uuid::now_v7(), Uuid::now_v7());
        let insert = |share: i16| {
            sqlx::query(
                "INSERT INTO drying.cost_items (company_id, category_id, share, position)
                 VALUES ($1, $2, $3, 0)",
            )
            .bind(company)
            .bind(category)
            .bind(share)
        };

        for share in [0, 101] {
            assert!(insert(share).execute(&pool).await.is_err(), "{share}");
        }
        insert(100).execute(&pool).await.unwrap();
        assert!(insert(50).execute(&pool).await.is_err());
    }
}
