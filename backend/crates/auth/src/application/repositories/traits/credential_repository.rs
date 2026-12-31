use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CredentialCount {
    pub sessions: i64,
    pub login_codes: i64,
    pub login_code_attempts: i64,
}

impl CredentialCount {
    pub fn is_zero(&self) -> bool {
        self.sessions == 0 && self.login_codes == 0 && self.login_code_attempts == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaleBefore {
    pub login_codes: DateTime<Utc>,
    pub login_code_attempts: DateTime<Utc>,
    pub sessions: DateTime<Utc>,
}

#[async_trait]
pub trait CredentialRepository: Send + Sync {
    async fn count_of_user(&self, user_id: Uuid) -> Result<CredentialCount, RepositoryError>;

    async fn purge_user(
        &self,
        user_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn count_stale(&self, before: &StaleBefore) -> Result<CredentialCount, RepositoryError>;

    async fn clean_up(
        &self,
        before: &StaleBefore,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError>;
}
