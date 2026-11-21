use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::key_json;
use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
use crate::enterprise::entities::integration_key::IntegrationKey;

pub struct RemoveIntegrationKeyRequest {
    pub id: Uuid,
}

pub struct RemoveIntegrationKeyResponse {
    pub data: IntegrationKey,
}

pub struct RemoveIntegrationKeyUseCase {
    integration_key_repository: Arc<dyn IntegrationKeyRepository>,
}

impl RemoveIntegrationKeyUseCase {
    pub fn new(integration_key_repository: Arc<dyn IntegrationKeyRepository>) -> Self {
        Self {
            integration_key_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveIntegrationKeyRequest,
    ) -> Result<RemoveIntegrationKeyResponse, UseCaseError> {
        actor.require("integration_key:delete")?;

        let mut key = self
            .integration_key_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("integration_key"))?;
        let before = key_json(&key);
        key.revoke(Utc::now());
        let action = ActionPerformed::new(
            actor,
            "auth.integration_key.remove",
            "integration_key",
            key.id(),
        )
        .before(before)
        .after(key_json(&key));

        if !self
            .integration_key_repository
            .revoke(&key, &action)
            .await?
        {
            return Err(UseCaseError::NotFound("integration_key"));
        }

        Ok(RemoveIntegrationKeyResponse { data: key })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::integration_key_repository::FakeIntegrationKeyRepository;
    use crate::application::usecases::integration_key::test_support::{key, owner, restricted};

    fn setup() -> (
        Arc<FakeIntegrationKeyRepository>,
        RemoveIntegrationKeyUseCase,
    ) {
        let keys = Arc::new(FakeIntegrationKeyRepository::default());
        (keys.clone(), RemoveIntegrationKeyUseCase::new(keys))
    }

    #[tokio::test]
    async fn revokes_the_key() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create", "partner:create"]);
        keys.insert(stored.clone());

        let response = usecase
            .handle(
                &restricted(company_id, &["integration_key:delete"]),
                RemoveIntegrationKeyRequest { id: stored.id() },
            )
            .await
            .unwrap();

        assert!(response.data.revoked_at().is_some());
        assert!(keys.all()[0].revoked_at().is_some());
        assert_eq!(
            keys.actions.lock().unwrap()[0].action,
            "auth.integration_key.remove"
        );
    }

    #[tokio::test]
    async fn a_revoked_key_is_not_found() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let mut stored = key(company_id, "Balança", &["ticket:create"]);
        stored.revoke(Utc::now());
        keys.insert(stored.clone());

        assert!(matches!(
            usecase
                .handle(
                    &owner(company_id),
                    RemoveIntegrationKeyRequest { id: stored.id() }
                )
                .await,
            Err(UseCaseError::NotFound("integration_key"))
        ));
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
                    RemoveIntegrationKeyRequest { id: stored.id() }
                )
                .await,
            Err(UseCaseError::NotFound("integration_key"))
        ));
        assert!(keys.all()[0].revoked_at().is_none());
    }

    #[tokio::test]
    async fn requires_the_delete_permission() {
        let (_, usecase) = setup();

        assert!(matches!(
            usecase
                .handle(
                    &restricted(Uuid::now_v7(), &["integration_key:update"]),
                    RemoveIntegrationKeyRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("integration_key:delete"))
        ));
    }
}
