use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::cost_center::CostCenter;

#[async_trait]
pub trait CostCenterRepository: Send + Sync {
    async fn list(&self, company_id: Uuid) -> Result<Vec<CostCenter>, RepositoryError>;

    /// The removed ones too: a past month keeps the cost of a center removed since.
    async fn list_with_removed(&self, company_id: Uuid)
    -> Result<Vec<CostCenter>, RepositoryError>;

    async fn find(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<CostCenter>, RepositoryError>;

    async fn register(
        &self,
        cost_center: &CostCenter,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    /// Whether a division of these employees, in effect at `at` or later, has the center.
    async fn in_use_from(
        &self,
        company_id: Uuid,
        id: Uuid,
        at: chrono::DateTime<chrono::Utc>,
        employee_ids: &[Uuid],
    ) -> Result<bool, RepositoryError>;

    async fn remove(
        &self,
        cost_center: &CostCenter,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        cost_center: &CostCenter,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
