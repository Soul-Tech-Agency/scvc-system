use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::Channel;
use uuid::Uuid;

use crate::enterprise::entities::contact_change::ContactChange;

#[async_trait]
pub trait ContactChangeRepository: Send + Sync {
    async fn find(
        &self,
        user_id: Uuid,
        channel: Channel,
    ) -> Result<Option<ContactChange>, RepositoryError>;

    async fn register(
        &self,
        change: &ContactChange,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;

    async fn apply(
        &self,
        change: &ContactChange,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn remove(
        &self,
        change: &ContactChange,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;
}
