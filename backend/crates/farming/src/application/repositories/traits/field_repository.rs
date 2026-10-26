use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::field::Field;

#[derive(Debug, Clone, Default)]
pub struct FieldFilter {
    pub property_id: Option<Uuid>,
    pub without_property: bool,
    pub search: Option<String>,
}

#[async_trait]
pub trait FieldRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Field>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Field>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &FieldFilter,
        page: &PageRequest,
    ) -> Result<Page<Field>, RepositoryError>;

    async fn name_taken(
        &self,
        company_id: Uuid,
        property_id: Option<Uuid>,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError>;

    async fn register(
        &self,
        field: &Field,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(&self, field: &Field, action: &ActionPerformed) -> Result<(), RepositoryError>;

    async fn purge(&self, field: &Field, action: &ActionPerformed) -> Result<(), RepositoryError>;
}
