use std::collections::HashSet;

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

    async fn of_tax(
        &self,
        company_id: Uuid,
        tax_id: Uuid,
    ) -> Result<Vec<MonthlyWithholding>, RepositoryError>;

    /// Those with a settlement, reversed ones included. What a system reversal took is no payment.
    async fn titles_ever_settled(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError>;
}
