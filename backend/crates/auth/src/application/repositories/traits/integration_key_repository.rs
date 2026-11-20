use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::integration_key::IntegrationKey;

#[async_trait]
pub trait IntegrationKeyRepository: Send + Sync {
    async fn exists_name(
        &self,
        company_id: Uuid,
        name: &str,
        except_id: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IntegrationKey>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<IntegrationKey>, RepositoryError>;

    async fn register(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn update(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;

    async fn revoke(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;

    async fn count_active(&self, company_id: Uuid) -> Result<u64, RepositoryError>;

    async fn revoke_company(
        &self,
        company_id: Uuid,
        now: DateTime<Utc>,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;
}
