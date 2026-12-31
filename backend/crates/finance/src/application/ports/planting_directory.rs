use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantingInfo {
    pub id: Uuid,
    pub field_name: String,
    pub harvest_id: Uuid,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineInfo {
    pub id: Uuid,
    pub name: String,
    pub active: bool,
}

#[async_trait]
pub trait PlantingDirectory: Send + Sync {
    async fn find(&self, company_id: Uuid, ids: &[Uuid])
    -> Result<Vec<PlantingInfo>, UseCaseError>;

    async fn machines(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<MachineInfo>, UseCaseError>;
}
