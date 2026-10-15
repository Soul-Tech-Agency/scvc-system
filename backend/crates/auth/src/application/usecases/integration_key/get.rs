use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
use crate::enterprise::entities::integration_key::IntegrationKey;

pub struct GetIntegrationKeyRequest {
    pub id: Uuid,
}

pub struct GetIntegrationKeyResponse {
    pub data: IntegrationKey,
}

pub struct GetIntegrationKeyUseCase {
    integration_key_repository: Arc<dyn IntegrationKeyRepository>,
}

impl GetIntegrationKeyUseCase {
    pub fn new(integration_key_repository: Arc<dyn IntegrationKeyRepository>) -> Self {
        Self {
            integration_key_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetIntegrationKeyRequest,
    ) -> Result<GetIntegrationKeyResponse, UseCaseError> {
        actor.require("integration_key:read")?;

        let key = self
            .integration_key_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("integration_key"))?;

        Ok(GetIntegrationKeyResponse { data: key })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::repositories::fakes::integration_key_repository::FakeIntegrationKeyRepository;
    use crate::application::usecases::fixtures::{key, restricted};

    #[tokio::test]
    async fn gets_a_key_of_the_company() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        let found = GetIntegrationKeyUseCase::new(repository)
            .handle(
                &restricted(company_id, &["integration_key:read"]),
                GetIntegrationKeyRequest { id: stored.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(found, stored);
    }

    #[tokio::test]
    async fn a_key_of_another_company_or_revoked_is_not_found() {
        let company_id = Uuid::now_v7();
        let foreign = key(Uuid::now_v7(), "Balança", &["ticket:create"]);
        let mut revoked = key(company_id, "Antiga", &["ticket:create"]);
        revoked.revoke(Utc::now());
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![
            foreign.clone(),
            revoked.clone(),
        ]));

        for id in [foreign.id(), revoked.id()] {
            assert!(matches!(
                GetIntegrationKeyUseCase::new(repository.clone())
                    .handle(
                        &restricted(company_id, &["integration_key:read"]),
                        GetIntegrationKeyRequest { id }
                    )
                    .await,
                Err(UseCaseError::NotFound("integration_key"))
            ));
        }
    }

    #[tokio::test]
    async fn needs_integration_key_read() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        assert!(matches!(
            GetIntegrationKeyUseCase::new(repository)
                .handle(
                    &restricted(company_id, &["ticket:create"]),
                    GetIntegrationKeyRequest { id: stored.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("integration_key:read"))
        ));
    }
}
