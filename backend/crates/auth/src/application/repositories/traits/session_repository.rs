use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::login_code::LoginCode;
use crate::enterprise::entities::session::Session;
use crate::enterprise::value_objects::secret::SecretHash;

#[async_trait]
pub trait SessionRepository: Send + Sync {
    async fn find_active(
        &self,
        user_id: Uuid,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<Session>, RepositoryError>;

    async fn list_active(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
        page: &PageRequest,
    ) -> Result<Page<Session>, RepositoryError>;

    async fn all_active(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Vec<Session>, RepositoryError>;

    /// Whether the user has a session, active or not, opened with this browser.
    async fn knows_device(
        &self,
        user_id: Uuid,
        device: &SecretHash,
    ) -> Result<bool, RepositoryError>;

    async fn open(
        &self,
        session: &Session,
        used_code: &LoginCode,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError>;

    async fn confirm_contact_change(
        &self,
        used_code: &LoginCode,
        kept: Uuid,
        ended_at: DateTime<Utc>,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError>;

    async fn save(
        &self,
        session: &Session,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn end(
        &self,
        user_id: Uuid,
        ids: &[Uuid],
        ended_at: DateTime<Utc>,
        action: &ActionPerformed,
        inbox: Option<&InboxEntry>,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError>;
}
