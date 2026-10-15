use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::partner_tax_profile::PartnerTaxProfile;

#[async_trait]
pub trait PartnerTaxProfileRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<Option<PartnerTaxProfile>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        profile_id: Option<Uuid>,
        page: &PageRequest,
    ) -> Result<Page<PartnerTaxProfile>, RepositoryError>;

    async fn set(
        &self,
        profile: &PartnerTaxProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn clear(
        &self,
        profile: &PartnerTaxProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
