use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::provision_opening::ProvisionOpening;

#[async_trait]
pub trait ProvisionOpeningRepository: Send + Sync {
    async fn list(
        &self,
        company_id: Uuid,
        employee_id: Option<Uuid>,
    ) -> Result<Vec<ProvisionOpening>, RepositoryError>;

    async fn set(
        &self,
        opening: &ProvisionOpening,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
