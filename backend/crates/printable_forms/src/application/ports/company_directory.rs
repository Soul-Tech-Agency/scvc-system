use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

#[async_trait]
pub trait CompanyDirectory: Send + Sync {
    async fn kind(&self, company_id: Uuid) -> Result<Option<CompanyKind>, UseCaseError>;
}
