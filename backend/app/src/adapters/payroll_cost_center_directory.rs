use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PayrollCostCenterDirectory {
    pool: PgPool,
}

impl PayrollCostCenterDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl staff::CostCenterDirectory for PayrollCostCenterDirectory {
    async fn exists(&self, company_id: Uuid, cost_center_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(payroll::cost_center_exists(&self.pool, company_id, cost_center_id).await?)
    }
}

#[cfg(test)]
mod tests {
    use staff::CostCenterDirectory;

    use super::*;

    #[sqlx::test]
    async fn finds_only_the_company_s_center_not_removed(pool: PgPool) {
        payroll::migrate(&pool).await.unwrap();
        let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
        let (silo, removed) = (Uuid::now_v7(), Uuid::now_v7());
        for (id, name, deleted) in [(silo, "silo 3", false), (removed, "silo 4", true)] {
            sqlx::query(
                "INSERT INTO payroll.cost_centers
                   (id, company_id, kind, name, name_key, version, created_at, deleted_at)
                 VALUES ($1, $2, 'silo', $3, $3, 1, now(), CASE WHEN $4 THEN now() END)",
            )
            .bind(id)
            .bind(company)
            .bind(name)
            .bind(deleted)
            .execute(&pool)
            .await
            .unwrap();
        }
        let directory = PayrollCostCenterDirectory::new(pool);

        assert!(directory.exists(company, silo).await.unwrap());
        assert!(!directory.exists(company, removed).await.unwrap());
        assert!(!directory.exists(elsewhere, silo).await.unwrap());
    }
}
