use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::settings::Settings;

#[async_trait]
pub trait SettingsRepository: Send + Sync {
    async fn get(&self, company_id: Uuid) -> Result<Settings, RepositoryError>;

    async fn save(
        &self,
        settings: &Settings,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
