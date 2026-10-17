use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use super::FakeFinance;
use crate::application::repositories::traits::monthly_withholding_repository::MonthlyWithholdingRepository;
use crate::enterprise::entities::monthly_withholding::MonthlyWithholding;

#[async_trait]
impl MonthlyWithholdingRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        tax_id: Uuid,
        month: NaiveDate,
    ) -> Result<Option<MonthlyWithholding>, RepositoryError> {
        Ok(self
            .state()
            .monthly_withholdings
            .iter()
            .find(|stored| {
                stored.company_id() == company_id
                    && stored.tax_id() == tax_id
                    && stored.month() == month
            })
            .copied())
    }
}
