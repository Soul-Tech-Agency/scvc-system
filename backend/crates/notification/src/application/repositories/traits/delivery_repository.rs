use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::enterprise::entities::delivery::Delivery;

#[async_trait]
pub trait DeliveryRepository: Send + Sync {
    async fn inbox_contains(&self, entry: &InboxEntry) -> Result<bool, RepositoryError>;

    async fn list_of_event(&self, event_id: Uuid) -> Result<Vec<Delivery>, RepositoryError>;

    async fn register(
        &self,
        delivery: &Delivery,
        action: &ActionPerformed,
        inbox: Option<&InboxEntry>,
    ) -> Result<(), RepositoryError>;

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError>;

    async fn count_of_user(&self, user_id: Uuid) -> Result<i64, RepositoryError>;

    async fn purge_user(
        &self,
        user_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;
}
