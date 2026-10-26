use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::enterprise::entities::drying_cost_items::DryingCostItems;

#[async_trait]
pub trait DryingCostItemRepository: Send + Sync {
    async fn find(&self, company_id: Uuid) -> Result<DryingCostItems, RepositoryError>;

    async fn replace(
        &self,
        items: &DryingCostItems,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompanyDataCounts {
    pub cost_items: i64,
}

impl CompanyDataCounts {
    pub fn is_empty(&self) -> bool {
        self.cost_items == 0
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
