use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait OwnerCount: Send + Sync {
    async fn owner_count(&self, company_id: Uuid) -> Result<u32, UseCaseError>;
}
