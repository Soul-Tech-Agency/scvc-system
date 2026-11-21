use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::LoginCodePurpose;
use uuid::Uuid;

use crate::enterprise::entities::login_code::LoginCode;

#[async_trait]
pub trait LoginCodeRepository: Send + Sync {
    async fn count_since(
        &self,
        destination: &str,
        since: DateTime<Utc>,
    ) -> Result<i64, RepositoryError>;

    async fn find_latest(
        &self,
        user_id: Uuid,
        purpose: LoginCodePurpose,
    ) -> Result<Option<LoginCode>, RepositoryError>;

    async fn register(
        &self,
        code: &LoginCode,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        inbox: Option<&InboxEntry>,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError>;

    async fn add_attempt(&self, id: Uuid) -> Result<bool, RepositoryError>;
}
