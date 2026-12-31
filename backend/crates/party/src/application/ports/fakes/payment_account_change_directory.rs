use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, UseCaseError};
use uuid::Uuid;

use crate::application::ports::payment_account_change_directory::{
    PaymentAccountChange, PaymentAccountChangeDirectory,
};

#[derive(Default)]
pub struct FakePaymentAccountChangeDirectory {
    changes: Vec<(Uuid, PaymentAccountChange)>,
}

impl FakePaymentAccountChangeDirectory {
    pub fn with(mut self, company_id: Uuid, change: PaymentAccountChange) -> Self {
        self.changes.push((company_id, change));
        self
    }
}

#[async_trait]
impl PaymentAccountChangeDirectory for FakePaymentAccountChangeDirectory {
    async fn changed_since(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
        limit: usize,
    ) -> Result<Page<PaymentAccountChange>, UseCaseError> {
        let mut found: Vec<PaymentAccountChange> = self
            .changes
            .iter()
            .filter(|(company, change)| *company == company_id && change.changed_at >= since)
            .map(|(_, change)| change.clone())
            .collect();
        found.sort_by_key(|change| std::cmp::Reverse(change.changed_at));
        let total = i64::try_from(found.len()).unwrap();
        found.truncate(limit);
        Ok(Page {
            items: found,
            total,
        })
    }
}
