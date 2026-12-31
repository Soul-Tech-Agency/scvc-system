use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait CompanyDirectory: Send + Sync {
    /// The company's name; `None` when it is removed.
    async fn name(&self, company_id: Uuid) -> Result<Option<String>, UseCaseError>;
}
