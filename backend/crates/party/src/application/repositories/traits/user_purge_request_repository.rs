use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use uuid::Uuid;

use crate::enterprise::entities::UserPurgeRequest;
use crate::enterprise::value_objects::UserPurgeStatus;

#[async_trait]
pub(crate) trait UserPurgeRequestRepository: Send + Sync {
    async fn find_open(&self, user_id: Uuid) -> Result<Option<UserPurgeRequest>, RepositoryError>;
    async fn find_by_id(&self, id: Uuid) -> Result<Option<UserPurgeRequest>, RepositoryError>;
    async fn find_due(&self, now: DateTime<Utc>) -> Result<Vec<UserPurgeRequest>, RepositoryError>;
    async fn register(
        &self,
        request: &UserPurgeRequest,
        replaced: Option<Uuid>,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;
    async fn update(
        &self,
        request: &UserPurgeRequest,
        from: UserPurgeStatus,
        action: &ActionPerformed,
        inbox: Option<&InboxEntry>,
    ) -> Result<bool, RepositoryError>;
    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError>;
}
