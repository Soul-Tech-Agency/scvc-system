use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompanyDataCounts {
    pub scales: i64,
    pub tickets: i64,
    pub participant_aliases: i64,
    pub product_aliases: i64,
    pub discount_aliases: i64,
    pub write_idempotency: i64,
}

impl CompanyDataCounts {
    pub fn is_empty(&self) -> bool {
        self.scales == 0
            && self.tickets == 0
            && self.participant_aliases == 0
            && self.product_aliases == 0
            && self.discount_aliases == 0
            && self.write_idempotency == 0
    }
}

#[async_trait]
pub trait CompanyDataRepository: Send + Sync {
    async fn count(&self, company_id: Uuid) -> Result<CompanyDataCounts, RepositoryError>;

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;
}
