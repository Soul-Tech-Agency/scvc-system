use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::enterprise::entities::monthly_withholding::MonthlyWithholding;

#[async_trait]
pub trait MonthlyWithholdingRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        tax_id: Uuid,
        month: NaiveDate,
    ) -> Result<Option<MonthlyWithholding>, RepositoryError>;
}
