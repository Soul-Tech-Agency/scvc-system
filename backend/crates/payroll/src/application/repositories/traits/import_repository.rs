use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::document::Document;
use crate::enterprise::entities::import::{Import, Mapping};

#[async_trait]
pub trait ImportRepository: Send + Sync {
    async fn add(
        &self,
        document: &Document,
        import: &Import,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Import>, RepositoryError>;

    async fn find_mapping(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Mapping>, RepositoryError>;

    async fn recorded_version(
        &self,
        company_id: Uuid,
        import_id: Uuid,
    ) -> Result<Option<(Uuid, i32)>, RepositoryError>;
}
