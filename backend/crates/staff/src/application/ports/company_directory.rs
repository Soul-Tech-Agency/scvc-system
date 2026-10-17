use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryCompany {
    pub name: String,
    pub document: String,
}

#[async_trait]
pub trait CompanyDirectory: Send + Sync {
    async fn find(&self, company_id: Uuid) -> Result<Option<DirectoryCompany>, UseCaseError>;
}
