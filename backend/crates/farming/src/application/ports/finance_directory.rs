use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantingExpense {
    pub planting_id: Uuid,
    pub kind: String,
    pub id: Uuid,
    pub description: String,
    pub category_name: Option<String>,
    pub date: NaiveDate,
    /// What it costs: its total less the discounts and what the supplier did not charge.
    pub amount: i64,
    /// The interest and fines paid on it, never part of `amount`.
    pub interest: i64,
    pub payroll: bool,
}

#[async_trait]
pub trait FinanceDirectory: Send + Sync {
    async fn planting_expenses(
        &self,
        company_id: Uuid,
        planting_ids: &[Uuid],
    ) -> Result<Vec<PlantingExpense>, UseCaseError>;

    /// The cents spent in the period that belong to no plantio, never with payroll.
    async fn general_expenses(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<i64, UseCaseError>;
}
