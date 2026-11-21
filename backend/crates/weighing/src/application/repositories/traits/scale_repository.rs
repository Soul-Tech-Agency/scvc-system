use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::Outcome;
use crate::enterprise::entities::Scale;

#[async_trait]
pub(crate) trait ScaleRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Scale>, RepositoryError>;
    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Scale>, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Scale>, RepositoryError>;
    async fn register(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn update(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn purge(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
}
