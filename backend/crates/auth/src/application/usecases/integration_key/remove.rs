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
            .find_by_id(actor.company_id(), request.id)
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
        self.integration_key_repository.save(&key, &action).await?;

        Ok(RemoveIntegrationKeyResponse { data: key })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::RepositoryError;

    use super::*;
    use crate::application::repositories::fakes::integration_key_repository::{
        FakeIntegrationKeyRepository, FakeKeyReadBeforeItsRevocation,
    };
    use crate::application::usecases::fixtures::{key, restricted};

    #[tokio::test]
    async fn revokes_the_key() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create", "ticket:read"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        let revoked = RemoveIntegrationKeyUseCase::new(repository.clone())
            .handle(
                &restricted(company_id, &["integration_key:delete"]),
                RemoveIntegrationKeyRequest { id: stored.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(revoked.revoked_at().is_some());
        assert_eq!(repository.stored(stored.id()), Some(revoked));
        let action = &repository.actions()[0];
        assert_eq!(action.action, "auth.integration_key.remove");
        assert!(action.before.as_ref().unwrap()["revoked_at"].is_null());
        assert!(action.after.as_ref().unwrap()["revoked_at"].is_string());
    }

    #[tokio::test]
    async fn a_key_of_another_company_is_not_found() {
        let stored = key(Uuid::now_v7(), "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        assert!(matches!(
            RemoveIntegrationKeyUseCase::new(repository.clone())
                .handle(
                    &restricted(Uuid::now_v7(), &["integration_key:delete"]),
                    RemoveIntegrationKeyRequest { id: stored.id() }
                )
                .await,
            Err(UseCaseError::NotFound("integration_key"))
        ));
        assert_eq!(repository.stored(stored.id()).unwrap().revoked_at(), None);
    }

    #[tokio::test]
    async fn a_revocation_read_before_another_one_conflicts_and_keeps_the_first_time() {
        let company_id = Uuid::now_v7();
        let stale = key(company_id, "Balança", &["ticket:create"]);
        let mut revoked = stale.clone();
        revoked.revoke(chrono::Utc::now());
        let inner = Arc::new(FakeIntegrationKeyRepository::with(vec![revoked.clone()]));
        let repository = Arc::new(FakeKeyReadBeforeItsRevocation::new(
            stale.clone(),
            inner.clone(),
        ));

        let result = RemoveIntegrationKeyUseCase::new(repository)
            .handle(
                &restricted(company_id, &["integration_key:delete"]),
                RemoveIntegrationKeyRequest { id: stale.id() },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert_eq!(inner.stored(stale.id()), Some(revoked));
        assert!(inner.actions().is_empty());
    }

    #[tokio::test]
    async fn needs_integration_key_delete() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        assert!(matches!(
            RemoveIntegrationKeyUseCase::new(repository)
                .handle(
                    &restricted(company_id, &["integration_key:update"]),
                    RemoveIntegrationKeyRequest { id: stored.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("integration_key:delete"))
        ));
    }
}
