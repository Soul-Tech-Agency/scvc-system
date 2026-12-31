use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// The company's sectors, which are payroll's cost centers.
#[async_trait]
pub trait CostCenterDirectory: Send + Sync {
    /// Whether the company has it, not removed.
    async fn exists(&self, company_id: Uuid, cost_center_id: Uuid) -> Result<bool, UseCaseError>;
}
