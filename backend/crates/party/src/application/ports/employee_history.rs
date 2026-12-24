use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// The partners the other modules know as employees, whatever their types are today.
#[async_trait]
pub trait EmployeeHistory: Send + Sync {
    async fn partner_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError>;
}
