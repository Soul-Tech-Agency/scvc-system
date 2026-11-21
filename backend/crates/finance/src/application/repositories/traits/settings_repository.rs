use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::Settings;

#[async_trait]
pub(crate) trait SettingsRepository: Send + Sync {
    async fn get(
        &self,
        company_id: Uuid,
        seed: &ActionPerformed,
    ) -> Result<Settings, RepositoryError>;
}
