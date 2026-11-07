use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait IntegrationKeyDirectory: Send + Sync {
    async fn is_active(&self, company_id: Uuid, key_id: Uuid) -> Result<bool, UseCaseError>;
}
