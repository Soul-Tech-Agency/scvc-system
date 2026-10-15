use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
use crate::application::usecases::require_system;

pub struct RevokeCompanyKeysRequest {
    pub inbox: InboxEntry,
}

pub struct RevokeCompanyKeysResponse {
    pub data: Vec<Uuid>,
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

        let ids = self
            .integration_key_repository
            .active_ids(actor.company_id())
            .await?;
        if ids.is_empty() {
            self.integration_key_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(RevokeCompanyKeysResponse { data: ids });
        }

        let action =
            ActionPerformed::new(actor, "auth.company_removed", "company", actor.company_id())
                .after(json!({ "integration_keys": ids.len() }));
        let revoked = self
            .integration_key_repository
            .revoke(
                actor.company_id(),
                &ids,
                Utc::now(),
                &action,
                &request.inbox,
            )
            .await?;

        Ok(RevokeCompanyKeysResponse {
            data: if revoked { ids } else { Vec::new() },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::integration_key_repository::FakeIntegrationKeyRepository;
    use crate::application::usecases::fixtures::{key, owner};

    fn request() -> RevokeCompanyKeysRequest {
        RevokeCompanyKeysRequest {
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "auth.CompanyRemoved",
            },
        }
    }

    #[tokio::test]
    async fn revokes_every_key_of_the_removed_company() {
        let company_id = Uuid::now_v7();
        let first = key(company_id, "Balança", &["ticket:create"]);
        let second = key(company_id, "ERP", &["partner:read"]);
        let foreign = key(Uuid::now_v7(), "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![
            first.clone(),
            second.clone(),
            foreign.clone(),
        ]));
        let request = request();
        let inbox = request.inbox;

        let revoked = RevokeCompanyKeysUseCase::new(repository.clone())
            .handle(&Actor::system(None, company_id), request)
            .await
            .unwrap()
            .data;

        assert_eq!(revoked.len(), 2);
        assert!(
            repository
                .stored(first.id())
                .unwrap()
                .revoked_at()
                .is_some()
        );
        assert!(
            repository
                .stored(second.id())
                .unwrap()
                .revoked_at()
                .is_some()
        );
        assert_eq!(repository.stored(foreign.id()).unwrap().revoked_at(), None);
        assert!(repository.inbox_contains(&inbox));
        let action = &repository.actions()[0];
        assert_eq!(action.action, "auth.company_removed");
        assert_eq!(action.entity, "company");
        assert_eq!(action.entity_id, company_id);
        assert_eq!(action.after, Some(json!({ "integration_keys": 2 })));
    }

    #[tokio::test]
    async fn an_event_delivered_twice_records_one_action() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![key(
            company_id,
            "Balança",
            &["ticket:create"],
        )]));
        let first = request();
        let again = RevokeCompanyKeysRequest { inbox: first.inbox };
        let usecase = RevokeCompanyKeysUseCase::new(repository.clone());
        usecase
            .handle(&Actor::system(None, company_id), first)
            .await
            .unwrap();

        let response = usecase
            .handle(&Actor::system(None, company_id), again)
            .await
            .unwrap();

        assert!(response.data.is_empty());
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn without_keys_records_only_the_inbox_entry() {
        let repository = Arc::new(FakeIntegrationKeyRepository::default());
        let request = request();
        let inbox = request.inbox;

        RevokeCompanyKeysUseCase::new(repository.clone())
            .handle(&Actor::system(None, Uuid::now_v7()), request)
            .await
            .unwrap();

        assert!(repository.inbox_contains(&inbox));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_revokes_a_companys_keys() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![key(
            company_id,
            "Balança",
            &["ticket:create"],
        )]));

        assert!(matches!(
            RevokeCompanyKeysUseCase::new(repository)
                .handle(&owner(company_id), request())
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
