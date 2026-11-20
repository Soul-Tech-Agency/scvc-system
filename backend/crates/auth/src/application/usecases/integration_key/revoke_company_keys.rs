use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
use crate::application::usecases::require_system;

pub struct RevokeCompanyKeysRequest {
    pub inbox: InboxEntry,
}

pub struct RevokeCompanyKeysResponse {
    pub data: u64,
}

pub struct RevokeCompanyKeysUseCase {
    integration_key_repository: Arc<dyn IntegrationKeyRepository>,
}

impl RevokeCompanyKeysUseCase {
    pub fn new(integration_key_repository: Arc<dyn IntegrationKeyRepository>) -> Self {
        Self {
            integration_key_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RevokeCompanyKeysRequest,
    ) -> Result<RevokeCompanyKeysResponse, UseCaseError> {
        require_system(actor.caller())?;

        let company_id = actor.company_id();
        let revoked = self
            .integration_key_repository
            .count_active(company_id)
            .await?;
        let action = ActionPerformed::new(actor, "auth.company_removed", "company", company_id)
            .after(json!({ "integration_keys": revoked }));

        let applied = self
            .integration_key_repository
            .revoke_company(company_id, Utc::now(), &action, &request.inbox)
            .await?;

        Ok(RevokeCompanyKeysResponse {
            data: if applied { revoked } else { 0 },
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::integration_key_repository::FakeIntegrationKeyRepository;
    use crate::application::usecases::integration_key::test_support::{key, owner};

    fn setup() -> (Arc<FakeIntegrationKeyRepository>, RevokeCompanyKeysUseCase) {
        let keys = Arc::new(FakeIntegrationKeyRepository::default());
        (keys.clone(), RevokeCompanyKeysUseCase::new(keys))
    }

    fn request(event_id: Uuid) -> RevokeCompanyKeysRequest {
        RevokeCompanyKeysRequest {
            inbox: InboxEntry {
                event_id,
                subscriber: "auth.CompanyRemoved",
            },
        }
    }

    #[tokio::test]
    async fn revokes_every_key_of_the_removed_company() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        keys.insert(key(company_id, "A", &["ticket:create"]));
        keys.insert(key(company_id, "B", &["ticket:create"]));
        keys.insert(key(Uuid::now_v7(), "C", &["ticket:create"]));

        let response = usecase
            .handle(&Actor::system(None, company_id), request(Uuid::now_v7()))
            .await
            .unwrap();

        assert_eq!(response.data, 2);
        for stored in keys.all() {
            assert_eq!(
                stored.revoked_at().is_some(),
                stored.company_id() == company_id
            );
        }
        let actions = keys.actions.lock().unwrap();
        assert_eq!(actions[0].action, "auth.company_removed");
        assert_eq!(actions[0].entity_id, company_id);
        assert_eq!(actions[0].after, Some(json!({ "integration_keys": 2 })));
    }

    #[tokio::test]
    async fn ignores_an_event_already_processed() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let event_id = Uuid::now_v7();
        usecase
            .handle(&Actor::system(None, company_id), request(event_id))
            .await
            .unwrap();
        keys.insert(key(company_id, "A", &["ticket:create"]));

        let response = usecase
            .handle(&Actor::system(None, company_id), request(event_id))
            .await
            .unwrap();

        assert_eq!(response.data, 0);
        assert!(keys.all()[0].revoked_at().is_none());
    }

    #[tokio::test]
    async fn only_the_system_can_run_it() {
        let (_, usecase) = setup();

        assert!(matches!(
            usecase
                .handle(&owner(Uuid::now_v7()), request(Uuid::now_v7()))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
