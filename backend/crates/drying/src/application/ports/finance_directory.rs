use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinanceCategory {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
}

#[async_trait]
pub trait FinanceDirectory: Send + Sync {
    async fn categories(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<FinanceCategory>, UseCaseError>;

    async fn category_expenses(
        &self,
        company_id: Uuid,
        category_ids: &[Uuid],
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<HashMap<Uuid, i64>, UseCaseError>;

    async fn drying_fee(&self, company_id: Uuid) -> Result<Option<i64>, UseCaseError>;
}
