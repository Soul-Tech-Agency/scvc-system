use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::assistant_authorization::AssistantAuthorization;
use crate::enterprise::entities::assistant_connection::{
    AssistantConnection, AssistantToken, CompanyRemoval, CompanyRemovalReason,
};
use crate::enterprise::value_objects::secret::SecretHash;

/// The `RepositoryError::Conflict` reason for a transaction the database aborted (deadlock or
/// serialization failure): nothing was written and the same request may be retried.
pub const RETRY_CONFLICT: &str = "retry";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionOwner {
    Company(Uuid),
    User(Uuid),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionsEnd {
    CompanyLeft(Uuid, CompanyRemovalReason),
    UserRemoved(Uuid),
}

impl ConnectionsEnd {
    pub fn owner(&self) -> ConnectionOwner {
        match self {
            Self::CompanyLeft(id, _) => ConnectionOwner::Company(*id),
            Self::UserRemoved(id) => ConnectionOwner::User(*id),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyConnection {
    pub connection: AssistantConnection,
    pub other_companies: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowRemoval {
    pub connection_id: Uuid,
    pub row_id: Uuid,
    pub only_company: Option<Uuid>,
    pub reason: CompanyRemovalReason,
    pub removed_by: Option<Uuid>,
    pub removed_at: DateTime<Utc>,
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
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError>;

    async fn redeem_code(
        &self,
        authorization: &AssistantAuthorization,
        connection: &AssistantConnection,
        tokens: &[AssistantToken],
        replaced: &[Uuid],
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError>;

    async fn find_token(
        &self,
        token_hash: &SecretHash,
    ) -> Result<Option<(AssistantToken, AssistantConnection)>, RepositoryError>;

    async fn rotate(
        &self,
        spent: &AssistantToken,
        tokens: &[AssistantToken],
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError>;

    async fn find_connection(
        &self,
        id: Uuid,
    ) -> Result<Option<AssistantConnection>, RepositoryError>;

    async fn find_replaceable(
        &self,
        user_id: Uuid,
        client_id: &str,
        redirect_uri: &str,
        resource: &str,
    ) -> Result<Vec<AssistantConnection>, RepositoryError>;

    async fn list_own_connections(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<AssistantConnection>, RepositoryError>;

    async fn list_company_connections(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CompanyConnection>, RepositoryError>;

    async fn revoke_connection(
        &self,
        connection: &AssistantConnection,
        actions: &[ActionPerformed],
    ) -> Result<bool, RepositoryError>;

    async fn remove_company(
        &self,
        removal: &RowRemoval,
        remove_action: &ActionPerformed,
        revoke_action: &ActionPerformed,
    ) -> Result<CompanyRemoval, RepositoryError>;

    async fn active_connection_ids(
        &self,
        owner: ConnectionOwner,
    ) -> Result<Vec<Uuid>, RepositoryError>;

    async fn revoke_connections(
        &self,
        end: ConnectionsEnd,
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
