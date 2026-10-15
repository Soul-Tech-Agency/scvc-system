use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use super::FakeFinance;
use crate::application::repositories::traits::settings_repository::SettingsRepository;
use crate::enterprise::entities::settings::Settings;

#[async_trait]
impl SettingsRepository for FakeFinance {
    async fn get(&self, company_id: Uuid) -> Result<Settings, RepositoryError> {
        Ok(self
            .state()
            .settings
            .iter()
            .find(|settings| settings.company_id() == company_id)
            .cloned()
            .unwrap_or_else(|| Settings::defaults(company_id)))
    }
}
