use std::collections::HashSet;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct FinancePayDirectory {
    pool: PgPool,
}

impl FinancePayDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl audit::PayDirectory for FinancePayDirectory {
    async fn pay_among(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        bills: &[Uuid],
    ) -> Result<HashSet<Uuid>, UseCaseError> {
        Ok(finance::find_pay_in_history(&self.pool, company_id, ids, bills).await?)
    }
}

#[cfg(test)]
mod tests {
    use audit::PayDirectory;

    use super::*;

    #[sqlx::test(migrations = false)]
    async fn answers_the_pay_of_the_company_and_the_bills_that_no_longer_exist(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let (company_id, payroll, gone) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, is_payroll, created_at)
             VALUES ($1, $2, 'Diárias', 'expense', true, now())",
        )
        .bind(payroll)
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();
        let directory = FinancePayDirectory::new(pool);
        let asked = [payroll, gone];

        let pay = directory.pay_among(company_id, &asked, &[]).await.unwrap();
        let with_bills = directory.pay_among(company_id, &asked, &[gone]).await;
        let elsewhere = directory.pay_among(Uuid::now_v7(), &asked, &[]).await;

        assert_eq!(pay, HashSet::from([payroll]));
        assert_eq!(with_bills.unwrap(), HashSet::from(asked));
        assert!(elsewhere.unwrap().is_empty());
    }
}
