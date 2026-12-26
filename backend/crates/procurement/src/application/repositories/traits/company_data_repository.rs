use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompanyProcurementCounts {
    pub purchase_requests: i64,
    pub quotes: i64,
    pub quote_files: i64,
    pub request_marks: i64,
    pub settings: i64,
}

impl CompanyProcurementCounts {
    pub fn is_empty(&self) -> bool {
        self.purchase_requests == 0 && self.quotes == 0 && self.settings == 0
    }
}

#[async_trait]
pub trait CompanyDataRepository: Send + Sync {
    async fn count(&self, company_id: Uuid) -> Result<CompanyProcurementCounts, RepositoryError>;

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn receive(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError>;
}
