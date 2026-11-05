use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

pub const OPENING_CHANGED: &str = "provision_openings_key";

use crate::enterprise::entities::provision_opening::ProvisionOpening;

#[async_trait]
pub trait ProvisionOpeningRepository: Send + Sync {
    async fn list(
        &self,
        company_id: Uuid,
        employee_id: Option<Uuid>,
    ) -> Result<Vec<ProvisionOpening>, RepositoryError>;

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ProvisionOpening>, RepositoryError>;

    async fn set(
        &self,
        opening: &ProvisionOpening,
        action: &(dyn for<'x> Fn(Option<&'x ProvisionOpening>) -> ActionPerformed + Send + Sync),
    ) -> Result<(), RepositoryError>;
}
