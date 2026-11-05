use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectoryEmployee {
    pub id: Uuid,
    pub partner_id: Uuid,
}

#[async_trait]
pub trait EmployeeDirectory: Send + Sync {
    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<DirectoryEmployee>, UseCaseError>;
}
