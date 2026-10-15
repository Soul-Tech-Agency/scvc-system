use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarvestInfo {
    pub id: Uuid,
    pub name: String,
    pub crop: String,
}

#[async_trait]
pub trait HarvestCatalog: Send + Sync {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<HarvestInfo>, UseCaseError>;
}
