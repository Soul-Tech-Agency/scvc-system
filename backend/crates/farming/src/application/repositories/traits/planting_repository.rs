use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::planting::Planting;

#[derive(Debug, Clone, Default)]
pub struct PlantingFilter {
    pub field_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub property_id: Option<Uuid>,
}

#[async_trait]
pub trait PlantingRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Planting>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Planting>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PlantingFilter,
    ) -> Result<Vec<Planting>, RepositoryError>;

    async fn exists(
        &self,
        company_id: Uuid,
        field_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<bool, RepositoryError>;

    async fn register(
        &self,
        planting: &Planting,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        planting: &Planting,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn purge(
        &self,
        planting: &Planting,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
