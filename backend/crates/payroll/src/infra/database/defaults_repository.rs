use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{charge_profile_repository, cost_center_repository, rubric_repository};
use crate::application::repositories::traits::defaults_repository::{
    Defaults, DefaultsRepository, SeededCounts,
};

pub struct PgDefaultsRepository {
    pool: PgPool,
}

impl PgDefaultsRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DefaultsRepository for PgDefaultsRepository {
    async fn seeded(&self, company_id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM payroll.cost_centers
                            WHERE company_id = $1 AND system_key = 'administrative')",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn seed(
        &self,
        company_id: Uuid,
        defaults: &Defaults,
        action: &(dyn Fn(SeededCounts) -> ActionPerformed + Send + Sync),
    ) -> Result<SeededCounts, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let mut counts = SeededCounts::default();
        let has_profile: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM payroll.charge_profiles WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&mut *tx)
        .await?;
        if !has_profile
            && charge_profile_repository::insert(&mut tx, &defaults.charge_profile).await?
        {
            counts.charge_profiles = 1;
        }
        let has_rubrics: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM payroll.rubrics WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&mut *tx)
        .await?;
        if !has_rubrics {
            counts.rubrics =
                rubric_repository::insert_many(&mut tx, company_id, &defaults.rubrics).await?;
        }
        counts.cost_centers = cost_center_repository::insert(
            &mut tx,
            &defaults.administrative,
            "ON CONFLICT (company_id, system_key) WHERE system_key IS NOT NULL DO NOTHING",
        )
        .await?;
        if counts.any() {
            outbox::enqueue(&mut tx, &action(counts), &[]).await?;
        }
        tx.commit().await?;
        Ok(counts)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::value_objects::CompanyKind;
    use shared_kernel::{Actor, now};

    use super::*;
    use crate::application::ports::fakes::FakeDirectories;
    use crate::application::usecases::defaults::ensure::{
        EnsurePayrollDefaultsRequest, EnsurePayrollDefaultsUseCase,
    };
    use crate::enterprise::entities::rubric::farm_october_2026;
    use crate::infra::database::testing::{actions, migrate};

    fn usecase(pool: &PgPool, company: Uuid, kind: CompanyKind) -> EnsurePayrollDefaultsUseCase {
        EnsurePayrollDefaultsUseCase::new(
            Arc::new(PgDefaultsRepository::new(pool.clone())),
            Arc::new(FakeDirectories::default().company(company, kind)),
        )
    }

    async fn count(pool: &PgPool, table: &str, company: Uuid) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM payroll.{table} WHERE company_id = $1"
        )))
        .bind(company)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn seeds_lazily_once_and_audits_only_the_first_time(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let usecase = usecase(&pool, company, CompanyKind::Farm);
        let actor = Actor::system(None, company);

        let first = usecase
            .handle(&actor, EnsurePayrollDefaultsRequest)
            .await
            .unwrap();
        let second = usecase
            .handle(&actor, EnsurePayrollDefaultsRequest)
            .await
            .unwrap();

        assert_eq!(first.data.rubrics, 11);
        assert_eq!(second.data, SeededCounts::default());
        assert_eq!(count(&pool, "charge_profiles", company).await, 1);
        assert_eq!(
            count(&pool, "charge_profile_third_parties", company).await,
            2
        );
        assert_eq!(count(&pool, "rubrics", company).await, 11);
        assert_eq!(count(&pool, "cost_centers", company).await, 1);
        assert_eq!(actions(&pool, "payroll.defaults.seed").await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn concurrent_seeds_insert_each_default_once(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let actor = Actor::system(None, company);
        let runs = (0..4).map(|_| {
            let usecase = usecase(&pool, company, CompanyKind::GrainMerchant);
            let actor = actor.clone();
            async move { usecase.handle(&actor, EnsurePayrollDefaultsRequest).await }
        });

        for result in futures_join(runs).await {
            result.unwrap();
        }

        assert_eq!(count(&pool, "charge_profiles", company).await, 1);
        assert_eq!(
            count(&pool, "charge_profile_third_parties", company).await,
            5
        );
        assert_eq!(count(&pool, "rubrics", company).await, 0);
        assert_eq!(count(&pool, "cost_centers", company).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_default_rubric_is_not_seeded_again(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let repository = PgDefaultsRepository::new(pool.clone());
        let mut tx = pool.begin().await.unwrap();
        rubric_repository::insert_many(&mut tx, company, &farm_october_2026(company, now())[..1])
            .await
            .unwrap();
        tx.commit().await.unwrap();
        sqlx::query("UPDATE payroll.rubrics SET deleted_at = now() WHERE company_id = $1")
            .bind(company)
            .execute(&pool)
            .await
            .unwrap();

        usecase(&pool, company, CompanyKind::Farm)
            .handle(&Actor::system(None, company), EnsurePayrollDefaultsRequest)
            .await
            .unwrap();

        assert_eq!(count(&pool, "rubrics", company).await, 1);
        assert!(repository.seeded(company).await.unwrap());
    }

    async fn futures_join<F, T>(futures: impl Iterator<Item = F>) -> Vec<T>
    where
        F: std::future::Future<Output = T> + Send + 'static,
        T: Send + 'static,
    {
        let handles: Vec<_> = futures.map(tokio::spawn).collect();
        let mut results = Vec::new();
        for handle in handles {
            results.push(handle.await.unwrap());
        }
        results
    }
}
