use std::collections::BTreeSet;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::application::ports::closed_months::ClosedMonths;

#[derive(Debug, Default)]
pub struct FakeClosedMonths(pub BTreeSet<NaiveDate>);

#[async_trait]
impl ClosedMonths for FakeClosedMonths {
    async fn closed(
        &self,
        _: Uuid,
        months: &[NaiveDate],
    ) -> Result<BTreeSet<NaiveDate>, RepositoryError> {
        Ok(months
            .iter()
            .filter(|month| self.0.contains(month))
            .copied()
            .collect())
    }
}
