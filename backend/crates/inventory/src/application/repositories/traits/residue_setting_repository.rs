use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::residue_setting::ResidueSetting;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResidueSettingChange {
    pub setting: ResidueSetting,
    pub expected_residue_product_id: Option<Uuid>,
}

#[async_trait]
pub trait ResidueSettingRepository: Send + Sync {
    async fn list(&self, company_id: Uuid) -> Result<Vec<ResidueSetting>, RepositoryError>;

    async fn save(
        &self,
        company_id: Uuid,
        changes: &[ResidueSettingChange],
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError>;
}
