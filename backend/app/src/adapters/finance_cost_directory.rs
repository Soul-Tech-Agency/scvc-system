use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct FinanceCostDirectory {
    pool: PgPool,
}

impl FinanceCostDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl drying::FinanceDirectory for FinanceCostDirectory {
    async fn categories(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<drying::FinanceCategory>, UseCaseError> {
        Ok(finance::find_categories(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|category| drying::FinanceCategory {
                id: category.id,
                name: category.name,
                kind: category.kind,
            })
            .collect())
    }

    async fn category_expenses(
        &self,
        company_id: Uuid,
        category_ids: &[Uuid],
        from: NaiveDate,
        to: NaiveDate,
        without_payroll: bool,
    ) -> Result<HashMap<Uuid, i64>, UseCaseError> {
        let pool = &self.pool;
        let expenses = if without_payroll {
            finance::find_category_expenses_without_payroll(
                pool,
                company_id,
                category_ids,
                from,
                to,
            )
            .await?
        } else {
            finance::find_category_expenses(pool, company_id, category_ids, from, to).await?
        };
        Ok(expenses
            .into_iter()
            .map(|expense| (expense.category_id, expense.amount))
            .collect())
    }

    async fn drying_fee(&self, company_id: Uuid) -> Result<Option<i64>, UseCaseError> {
        Ok(finance::find_settings(&self.pool, company_id)
            .await?
            .drying_cleaning_fee_per_sack)
    }
}

#[cfg(test)]
mod tests {
    use drying::FinanceDirectory;

    use super::*;

    async fn category_with_expense(pool: &PgPool, company_id: Uuid, name: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ($1, $2, $3, 'expense', now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
        let account_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.accounts
               (id, company_id, name, kind, opening_balance, opening_on, created_at)
             VALUES ($1, $2, $3, 'cash', 0, '2026-01-01', now())",
        )
        .bind(account_id)
        .bind(company_id)
        .bind(account_id.to_string())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.transactions
               (id, company_id, account_id, direction, amount, occurred_on, description, origin,
                category_id, created_at)
             VALUES ($1, $2, $3, 'out', 150000, '2026-03-10', 'Lenha', 'manual', $4, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(account_id)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    async fn fee_of(pool: &PgPool, company_id: Uuid, fee: i64) {
        sqlx::query(
            "INSERT INTO finance.settings
               (company_id, withdrawal_markup_per_sack, drying_cleaning_fee_per_sack)
             VALUES ($1, 0, $2)",
        )
        .bind(company_id)
        .bind(fee)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test]
    async fn drying_gets_the_categories_expenses_and_fee_of_the_company_only(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let other_company = Uuid::now_v7();
        let firewood = category_with_expense(&pool, company_id, "Lenha").await;
        let other = category_with_expense(&pool, other_company, "Energia").await;
        fee_of(&pool, other_company, 120).await;
        let directory = FinanceCostDirectory::new(pool.clone());
        let (from, to) = (
            NaiveDate::from_ymd_opt(2026, 3, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 3, 31).unwrap(),
        );

        assert_eq!(
            directory
                .categories(company_id, &[firewood, other])
                .await
                .unwrap(),
            [drying::FinanceCategory {
                id: firewood,
                name: "Lenha".to_string(),
                kind: "expense".to_string(),
            }]
        );
        assert_eq!(
            directory
                .category_expenses(company_id, &[firewood, other], from, to, false)
                .await
                .unwrap(),
            HashMap::from([(firewood, 150000)])
        );
        let salaries = category_with_expense(&pool, company_id, "Salários").await;
        sqlx::query("UPDATE finance.categories SET is_payroll = true WHERE id = $1")
            .bind(salaries)
            .execute(&pool)
            .await
            .unwrap();
        for (without_payroll, expected) in [
            (
                false,
                HashMap::from([(firewood, 150000), (salaries, 150000)]),
            ),
            (true, HashMap::from([(firewood, 150000)])),
        ] {
            let found = directory
                .category_expenses(company_id, &[firewood, salaries], from, to, without_payroll)
                .await;
            assert_eq!(found.unwrap(), expected);
        }
        assert_eq!(directory.drying_fee(company_id).await.unwrap(), None);
        fee_of(&pool, company_id, 90).await;
        assert_eq!(directory.drying_fee(company_id).await.unwrap(), Some(90));
        assert_eq!(
            directory.drying_fee(other_company).await.unwrap(),
            Some(120)
        );
    }
}
