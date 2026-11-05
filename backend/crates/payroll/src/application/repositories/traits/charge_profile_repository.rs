use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::charge_profile::ChargeProfile;

pub const NOT_AFTER_LATEST: &str = "charge_profiles_not_after_latest";

#[async_trait]
pub trait ChargeProfileRepository: Send + Sync {
    async fn list(&self, company_id: Uuid) -> Result<Vec<ChargeProfile>, RepositoryError>;

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ChargeProfile>, RepositoryError>;

    async fn add(
        &self,
        profile: &ChargeProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn supersede(
        &self,
        old: &ChargeProfile,
        replacement: &ChargeProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn confirm(
        &self,
        profile: &ChargeProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
