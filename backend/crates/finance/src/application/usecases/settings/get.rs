use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::SettingsRepository;
use crate::application::usecases::settings_seed;
use crate::enterprise::entities::Settings;

pub(crate) struct GetSettingsRequest;

pub(crate) struct GetSettingsResponse {
    pub(crate) data: Settings,
}

pub(crate) struct GetSettingsUseCase {
    settings_repository: Arc<dyn SettingsRepository>,
}

impl GetSettingsUseCase {
    pub(crate) fn new(settings_repository: Arc<dyn SettingsRepository>) -> Self {
        Self {
            settings_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        _request: GetSettingsRequest,
    ) -> Result<GetSettingsResponse, UseCaseError> {
        let data = self
            .settings_repository
            .get(actor.company_id(), &settings_seed(actor))
            .await?;
        Ok(GetSettingsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::restricted;

    #[tokio::test]
    async fn any_member_reads_the_defaults() {
        let settings = GetSettingsUseCase::new(FakeFinance::new())
            .handle(&restricted(Uuid::now_v7(), &[]), GetSettingsRequest)
            .await
            .unwrap()
            .data;
        assert_eq!(settings.withdrawal_markup_per_sack(), 1000);
        assert_eq!(settings.drying_cleaning_fee_per_sack(), None);
    }
}
