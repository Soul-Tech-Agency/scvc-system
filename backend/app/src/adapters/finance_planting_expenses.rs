use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

pub struct FinancePlantingExpenses;

#[async_trait]
impl farming::FinanceDirectory for FinancePlantingExpenses {
    async fn planting_expenses(
        &self,
        _company_id: Uuid,
        _planting_ids: &[Uuid],
    ) -> Result<Vec<farming::PlantingExpense>, UseCaseError> {
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use farming::FinanceDirectory;

    use super::*;

    #[tokio::test]
    async fn answers_no_expenses_until_finance_links_them_to_plantings() {
        let expenses = FinancePlantingExpenses
            .planting_expenses(Uuid::now_v7(), &[Uuid::now_v7()])
            .await
            .unwrap();

        assert!(expenses.is_empty());
    }
}
