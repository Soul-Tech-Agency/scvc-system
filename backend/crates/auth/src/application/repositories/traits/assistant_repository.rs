use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::assistant_authorization::AssistantAuthorization;
use crate::enterprise::entities::assistant_connection::{AssistantConnection, AssistantToken};
use crate::enterprise::value_objects::secret::SecretHash;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionOwner {
    Company(Uuid),
    User(Uuid),
}

#[async_trait]
pub trait AssistantRepository: Send + Sync {
    async fn find_authorization(
        &self,
        id: Uuid,
    ) -> Result<Option<AssistantAuthorization>, RepositoryError>;

    async fn find_authorization_by_code(
        &self,
        code_hash: &SecretHash,
    ) -> Result<Option<AssistantAuthorization>, RepositoryError>;

    async fn register_authorization(
        &self,
        authorization: &AssistantAuthorization,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn decide_authorization(
        &self,
        authorization: &AssistantAuthorization,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn redeem_code(
        &self,
        authorization: &AssistantAuthorization,
        connection: &AssistantConnection,
        tokens: &[AssistantToken],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn find_token(
        &self,
        token_hash: &SecretHash,
    ) -> Result<Option<(AssistantToken, AssistantConnection)>, RepositoryError>;

    async fn rotate(
        &self,
        spent: &AssistantToken,
        tokens: &[AssistantToken],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn find_connection(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AssistantConnection>, RepositoryError>;

    async fn list_connections(
        &self,
        company_id: Uuid,
        user_id: Option<Uuid>,
        page: &PageRequest,
    ) -> Result<Page<AssistantConnection>, RepositoryError>;

    async fn revoke_connection(
        &self,
        id: Uuid,
        revoked_at: DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;

    async fn active_connection_ids(
        &self,
        owner: ConnectionOwner,
    ) -> Result<Vec<Uuid>, RepositoryError>;

    async fn revoke_connections(
        &self,
        owner: ConnectionOwner,
        revoked_at: DateTime<Utc>,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn count_connections(&self, owner: ConnectionOwner) -> Result<i64, RepositoryError>;

    async fn purge_connections(
        &self,
        owner: ConnectionOwner,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError>;

    async fn count_stale(&self, before: DateTime<Utc>) -> Result<i64, RepositoryError>;

    async fn clean_up(
        &self,
        before: DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
