use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompanyDataCounts {
    pub properties: i64,
    pub fields: i64,
    pub machines: i64,
    pub plantings: i64,
    pub applications: i64,
    pub harvest_records: i64,
    pub write_idempotency: i64,
}

impl CompanyDataCounts {
    pub fn is_empty(&self) -> bool {
        self.properties == 0
            && self.fields == 0
            && self.machines == 0
            && self.plantings == 0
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
