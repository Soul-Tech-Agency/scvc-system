use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::enterprise::entities::dashboard::Dashboard;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PurgeScope {
    User(Uuid),
    Company(Uuid),
}

#[async_trait]
pub trait DashboardRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Dashboard>, RepositoryError>;

    async fn insert(
        &self,
        dashboard: &Dashboard,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn update(
        &self,
        dashboard: &Dashboard,
        read_version: i32,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn count(&self, scope: PurgeScope) -> Result<i64, RepositoryError>;

    async fn purge(
        &self,
        scope: PurgeScope,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;
}
