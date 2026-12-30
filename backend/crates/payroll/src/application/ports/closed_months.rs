use std::collections::BTreeSet;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{PeriodScope, RepositoryError};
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

pub fn month_closed(month: NaiveDate) -> RepositoryError {
    RepositoryError::PeriodClosed {
        message: format!(
            "O mês {} está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.",
            month.format("%m/%Y")
        ),
        scope: PeriodScope::Month,
        month,
        account_id: None,
    }
}
