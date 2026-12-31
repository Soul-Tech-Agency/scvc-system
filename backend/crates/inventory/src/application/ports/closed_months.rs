use std::collections::BTreeSet;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use uuid::Uuid;

#[async_trait]
pub trait ClosedMonths: Send + Sync {
    /// Which of these months (each as its first day) the company closed in the financeiro.
    async fn closed(
        &self,
        company_id: Uuid,
        months: &[NaiveDate],
    ) -> Result<BTreeSet<NaiveDate>, RepositoryError>;
}
