use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use super::FakeProcurement;
use crate::application::repositories::traits::settings_repository::SettingsRepository;
use crate::enterprise::entities::settings::Settings;

#[async_trait]
impl SettingsRepository for FakeProcurement {
    async fn get(&self, company_id: Uuid) -> Result<Settings, RepositoryError> {
        Ok(self
            .state()
            .settings
            .iter()
            .find(|settings| settings.company_id() == company_id)
            .cloned()
            .unwrap_or_else(|| Settings::defaults(company_id)))
    }

    async fn save(
        &self,
        settings: &Settings,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut state = self.state();
        state
            .settings
            .retain(|stored| stored.company_id() != settings.company_id());
        state.settings.push(settings.clone());
        state.actions.push(action.clone());
        Ok(())
    }
}
