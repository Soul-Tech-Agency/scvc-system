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
            .find(actor.company_id(), request.id)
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
    use crate::application::usecases::integration_key::test_support::{key, owner, restricted};

    fn setup() -> (Arc<FakeIntegrationKeyRepository>, GetIntegrationKeyUseCase) {
        let keys = Arc::new(FakeIntegrationKeyRepository::default());
        (keys.clone(), GetIntegrationKeyUseCase::new(keys))
    }

    #[tokio::test]
    async fn gets_a_key_of_the_company() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        keys.insert(stored.clone());

        let response = usecase
            .handle(
                &restricted(company_id, &["integration_key:read"]),
                GetIntegrationKeyRequest { id: stored.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data, stored);
    }

    #[tokio::test]
    async fn does_not_find_a_key_of_another_company() {
        let (keys, usecase) = setup();
        let stored = key(Uuid::now_v7(), "Balança", &["ticket:create"]);
        keys.insert(stored.clone());

        assert!(matches!(
            usecase
                .handle(
                    &owner(Uuid::now_v7()),
                    GetIntegrationKeyRequest { id: stored.id() }
                )
                .await,
            Err(UseCaseError::NotFound("integration_key"))
        ));
    }

    #[tokio::test]
    async fn does_not_find_a_revoked_key() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let mut stored = key(company_id, "Balança", &["ticket:create"]);
        stored.revoke(Utc::now());
        keys.insert(stored.clone());

        assert!(matches!(
            usecase
                .handle(
                    &owner(company_id),
                    GetIntegrationKeyRequest { id: stored.id() }
                )
                .await,
            Err(UseCaseError::NotFound("integration_key"))
        ));
    }

    #[tokio::test]
    async fn requires_the_read_permission() {
        let (_, usecase) = setup();

        assert!(matches!(
            usecase
                .handle(
                    &restricted(Uuid::now_v7(), &["partner:read"]),
                    GetIntegrationKeyRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("integration_key:read"))
        ));
    }
}
