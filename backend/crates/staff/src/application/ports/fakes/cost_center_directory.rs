use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::cost_center_directory::CostCenterDirectory;

/// The `(company, cost center)` pairs that exist.
#[derive(Default, Clone)]
pub struct FakeCostCenterDirectory(pub Vec<(Uuid, Uuid)>);

#[async_trait]
impl CostCenterDirectory for FakeCostCenterDirectory {
    async fn exists(&self, company_id: Uuid, cost_center_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self.0.contains(&(company_id, cost_center_id)))
    }
}
