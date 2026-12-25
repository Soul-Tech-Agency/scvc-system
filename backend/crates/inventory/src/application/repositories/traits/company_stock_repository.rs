use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompanyStockCounts {
    pub products: i64,
    pub harvests: i64,
    pub balances: i64,
    pub movements: i64,
    pub write_idempotency: i64,
}

impl CompanyStockCounts {
    pub fn is_empty(&self) -> bool {
        self.products == 0
            && self.harvests == 0
            && self.balances == 0
            && self.movements == 0
            && self.write_idempotency == 0
    }
}

pub type RecordPurge<'a> = &'a (dyn Fn(&CompanyStockCounts) -> ActionPerformed + Send + Sync);

#[async_trait]
pub trait CompanyStockRepository: Send + Sync {
    async fn count(&self, company_id: Uuid) -> Result<CompanyStockCounts, RepositoryError>;

    async fn purge(
        &self,
        company_id: Uuid,
        inbox: &InboxEntry,
        record: RecordPurge<'_>,
    ) -> Result<Option<CompanyStockCounts>, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;
}
