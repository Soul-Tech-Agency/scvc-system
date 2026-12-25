use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::enterprise::entities::dashboard::Dashboard;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PurgeScope {
    User(Uuid),
    Company(Uuid),
}

#[derive(Debug, Clone, PartialEq)]
pub struct EndedDashboard {
    pub id: Uuid,
    pub company_id: Uuid,
    pub user_id: Uuid,
    pub version: i32,
    pub layout: serde_json::Value,
    /// The JSON pointers of the personal data in `layout`.
    pub personal_fields: Vec<String>,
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

    async fn find_created_until(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        created_until: DateTime<Utc>,
    ) -> Result<Option<EndedDashboard>, RepositoryError>;

    async fn delete(
        &self,
        dashboard: &EndedDashboard,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn count(&self, scope: PurgeScope) -> Result<i64, RepositoryError>;

    async fn purge(
        &self,
        scope: PurgeScope,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;
}
