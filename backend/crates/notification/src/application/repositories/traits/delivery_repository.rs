use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::enterprise::entities::Delivery;

pub(crate) type PurgeAction<'a> = dyn Fn(u64) -> ActionPerformed + Send + Sync + 'a;

#[async_trait]
pub(crate) trait DeliveryRepository: Send + Sync {
    async fn is_processed(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError>;
    async fn list_by_event(&self, event_id: Uuid) -> Result<Vec<Delivery>, RepositoryError>;
    async fn register(
        &self,
        delivery: &Delivery,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError>;
    async fn purge_user(
        &self,
        user_id: Uuid,
        inbox: &InboxEntry,
        action: &PurgeAction<'_>,
    ) -> Result<Option<u64>, RepositoryError>;
    async fn purge_sent_before(
        &self,
        before: DateTime<Utc>,
        limit: i64,
    ) -> Result<u64, RepositoryError>;
    async fn record_action(&self, action: &ActionPerformed) -> Result<(), RepositoryError>;
}
