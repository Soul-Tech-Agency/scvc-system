use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::session::Session;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DataCounts {
    pub codes: u64,
    pub sessions: u64,
}

#[async_trait]
pub trait SessionRepository: Send + Sync {
    async fn register(
        &self,
        session: &Session,
        code_id: Uuid,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError>;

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

    async fn count_active(&self, user_id: Uuid, now: DateTime<Utc>)
    -> Result<u64, RepositoryError>;

    async fn end(&self, session: &Session, action: &ActionPerformed)
    -> Result<(), RepositoryError>;

    async fn end_all(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
        action: &ActionPerformed,
        inbox: Option<&InboxEntry>,
    ) -> Result<bool, RepositoryError>;

    async fn count_user_data(&self, user_id: Uuid) -> Result<DataCounts, RepositoryError>;

    async fn purge_user(
        &self,
        user_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn count_stale(
        &self,
        codes_before: DateTime<Utc>,
        sessions_before: DateTime<Utc>,
    ) -> Result<DataCounts, RepositoryError>;

    async fn clean_up(
        &self,
        codes_before: DateTime<Utc>,
        sessions_before: DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<DataCounts, RepositoryError>;
}
