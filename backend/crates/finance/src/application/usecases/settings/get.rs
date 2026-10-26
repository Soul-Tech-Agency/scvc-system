use shared_kernel::{Actor, UseCaseError};

use super::{Shareholder, shareholders};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::settings::Settings;

pub struct GetSettingsRequest;

pub struct GetSettingsResponse {
    pub data: Settings,
    pub shareholders: Vec<Shareholder>,
}

pub struct GetSettingsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetSettingsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GetSettingsRequest,
    ) -> Result<GetSettingsResponse, UseCaseError> {
        let settings = self.repositories.settings.get(actor.company_id()).await?;
        let shareholders = shareholders(&self.ports, &settings).await?;
        Ok(GetSettingsResponse {
            data: settings,
            shareholders,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn any_member_reads_the_defaults_before_anything_is_set() {
        let kit = Kit::new();

        let settings = GetSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.member(&[]), GetSettingsRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(settings.company_id(), kit.company_id);
        assert_eq!(settings.withdrawal_markup_per_sack(), 1_000);
        assert_eq!(settings.drying_cleaning_fee_per_sack(), None);
    }

    #[tokio::test]
    async fn reads_the_settings_of_the_active_company_only() {
        let kit = Kit::new();
        let other = Kit::new();
        other.settings(Some(500));

        let settings = GetSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), GetSettingsRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(settings.drying_cleaning_fee_per_sack(), None);
    }
}
