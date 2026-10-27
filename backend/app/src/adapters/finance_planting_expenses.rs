use async_trait::async_trait;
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
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use farming::FinanceDirectory;

    use super::*;

    #[sqlx::test]
    async fn reads_finances_expenses_of_the_plantings_asked(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();

        let expenses = FinancePlantingExpenses::new(pool)
            .planting_expenses(Uuid::now_v7(), &[Uuid::now_v7()])
            .await
            .unwrap();

        assert!(expenses.is_empty());
    }
}
