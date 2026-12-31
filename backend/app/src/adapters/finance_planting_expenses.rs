use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct FinancePlantingExpenses {
    pool: PgPool,
}

impl FinancePlantingExpenses {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl farming::FinanceDirectory for FinancePlantingExpenses {
    async fn planting_expenses(
        &self,
        company_id: Uuid,
        planting_ids: &[Uuid],
    ) -> Result<Vec<farming::PlantingExpense>, UseCaseError> {
        Ok(
            finance::find_planting_expenses(&self.pool, company_id, planting_ids)
                .await?
                .into_iter()
                .map(|expense| farming::PlantingExpense {
                    planting_id: expense.planting_id,
                    kind: expense.kind,
                    id: expense.id,
                    description: expense.description,
                    category_name: expense.category_name,
                    date: expense.date,
                    amount: expense.amount,
                    interest: expense.interest,
                    payroll: expense.payroll,
                })
                .collect(),
        )
    }

    async fn general_expenses(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<i64, UseCaseError> {
        Ok(finance::find_general_expenses(&self.pool, company_id, from, to).await?)
    }
}

#[cfg(test)]
mod tests {
    use farming::FinanceDirectory;

    use super::*;

    #[sqlx::test]
    async fn reads_finances_expenses_of_the_plantings_asked(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let (company_id, planting_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO finance.accounts
               (id, company_id, name, kind, opening_balance, opening_on, created_at)
               VALUES ('{planting_id}', '{company_id}', 'Caixa', 'cash', 0, '2026-01-01', now());
             INSERT INTO finance.categories (id, company_id, name, kind, created_at)
               VALUES ('{planting_id}', '{company_id}', 'Serviços', 'expense', now());
             INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, planting_id,
                created_at)
               VALUES ('{planting_id}', '{company_id}', 'payable', gen_random_uuid(),
                       'Pulverização', '{planting_id}', 'manual', '{planting_id}', now());
             INSERT INTO finance.installments
               (title_id, company_id, number, due_on, amount, settled)
               VALUES ('{planting_id}', '{company_id}', 1, '2026-03-10', 1000000, 1000000);
             INSERT INTO finance.settlements
               (id, company_id, title_id, installment_number, account_id, amount, interest,
                discount, settled_on, created_at)
               VALUES ('{planting_id}', '{company_id}', '{planting_id}', 1, '{planting_id}',
                       1000000, 15000, 50000, '2026-03-10', now());"
        )))
        .execute(&pool)
        .await
        .unwrap();
        let directory = FinancePlantingExpenses::new(pool);

        let expenses = directory
            .planting_expenses(company_id, &[planting_id])
            .await
            .unwrap();
        let elsewhere = directory
            .planting_expenses(Uuid::now_v7(), &[planting_id])
            .await
            .unwrap();

        assert_eq!(expenses.len(), 1);
        assert_eq!(
            (expenses[0].amount, expenses[0].interest),
            (950_000, 15_000)
        );
        assert!(elsewhere.is_empty());
    }
}
