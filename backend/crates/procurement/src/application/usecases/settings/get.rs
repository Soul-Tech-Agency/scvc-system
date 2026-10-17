use shared_kernel::{Actor, UseCaseError};

use crate::application::usecases::Repositories;
use crate::enterprise::entities::settings::Settings;

pub struct GetSettingsRequest;

pub struct GetSettingsResponse {
    pub data: Settings,
}

pub struct GetSettingsUseCase {
    repositories: Repositories,
}

impl GetSettingsUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GetSettingsRequest,
    ) -> Result<GetSettingsResponse, UseCaseError> {
        let data = self.repositories.settings.get(actor.company_id()).await?;
        Ok(GetSettingsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn any_member_reads_the_defaults_without_writing_them() {
        let kit = Kit::new();

        let settings = GetSettingsUseCase::new(kit.repositories.clone())
            .handle(&kit.member(&[]), GetSettingsRequest)
            .await
            .unwrap()
            .data;

        assert!(!settings.approval_required());
        assert!(kit.store.state().settings.is_empty());
    }

    #[tokio::test]
    async fn reads_only_the_companys_settings() {
        let kit = Kit::new();
        let other = Kit::new();
        other.require_approval();
        kit.store.seed(|state| {
            state
                .settings
                .extend(other.store.state().settings.iter().cloned())
        });

        let settings = GetSettingsUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), GetSettingsRequest)
            .await
            .unwrap()
            .data;

        assert!(!settings.approval_required());
    }
}
