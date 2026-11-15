use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryField {
    pub id: Uuid,
    pub name: String,
}

#[async_trait]
pub trait FarmingDirectory: Send + Sync {
    async fn find_field(
        &self,
        company_id: Uuid,
        field_id: Uuid,
    ) -> Result<Option<DirectoryField>, UseCaseError>;
}
