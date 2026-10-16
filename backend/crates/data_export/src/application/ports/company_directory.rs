use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait CompanyDirectory: Send + Sync {
    async fn document(&self, company_id: Uuid) -> Result<Option<String>, UseCaseError>;
}
