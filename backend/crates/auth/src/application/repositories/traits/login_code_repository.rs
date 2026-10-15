use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::LoginCodePurpose;
use uuid::Uuid;

use crate::enterprise::entities::login_code::{LoginCode, SendLimit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issue {
    Issued,
    Limited,
    AlreadyProcessed,
}

#[async_trait]
pub trait LoginCodeRepository: Send + Sync {
    async fn latest(
        &self,
        user_id: Uuid,
        purposes: &[LoginCodePurpose],
    ) -> Result<Vec<LoginCode>, RepositoryError>;

    async fn issue(
        &self,
        code: &LoginCode,
        limits: &[SendLimit],
        action: &ActionPerformed,
        events: &[EventEnvelope],
        inbox: Option<&InboxEntry>,
    ) -> Result<Issue, RepositoryError>;

    async fn record_attempt(
        &self,
        code: &LoginCode,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;
}
