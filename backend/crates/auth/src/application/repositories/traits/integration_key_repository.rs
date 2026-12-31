use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::integration_key::IntegrationKey;

pub const KEYS_OF_A_COMPANY_CONFLICT: &str = "auth.integration_keys.of_a_company";

#[async_trait]
pub trait IntegrationKeyRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IntegrationKey>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<IntegrationKey>, RepositoryError>;

    async fn active_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError>;

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    /// `Conflict(KEYS_OF_A_COMPANY_CONFLICT)` when the company already has `KEYS_OF_A_COMPANY` keys
    /// not revoked.
    async fn register(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn update(
        &self,
        previous: &IntegrationKey,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn revoke(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        revoked_at: DateTime<Utc>,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn count_of_company(&self, company_id: Uuid) -> Result<i64, RepositoryError>;

    async fn purge_company(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError>;
}
