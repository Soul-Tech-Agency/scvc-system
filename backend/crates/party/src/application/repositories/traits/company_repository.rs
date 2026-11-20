use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::Document;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::Company;

#[async_trait]
pub(crate) trait CompanyRepository: Send + Sync {
    async fn exists_document(&self, document: &Document) -> Result<bool, RepositoryError>;
    async fn find_by_id(&self, id: Uuid) -> Result<Option<Company>, RepositoryError>;
    async fn find_by_user(&self, user_id: Uuid) -> Result<Vec<Company>, RepositoryError>;
    async fn list_by_member(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Company>, RepositoryError>;
    async fn register(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;
    async fn save(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;
}
