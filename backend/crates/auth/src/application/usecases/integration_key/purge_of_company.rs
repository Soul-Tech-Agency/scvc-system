use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
use crate::application::usecases::require_system;

pub struct PurgeCompanyKeysRequest {
    pub inbox: InboxEntry,
}

pub struct PurgeCompanyKeysResponse {
    pub data: i64,
}

pub struct PurgeCompanyKeysUseCase {
    integration_key_repository: Arc<dyn IntegrationKeyRepository>,
}

impl PurgeCompanyKeysUseCase {
    pub fn new(integration_key_repository: Arc<dyn IntegrationKeyRepository>) -> Self {
        Self {
            integration_key_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyKeysRequest,
    ) -> Result<PurgeCompanyKeysResponse, UseCaseError> {
        require_system(actor.caller())?;

        let count = self
            .integration_key_repository
            .count_of_company(actor.company_id())
            .await?;
        if count == 0 {
            self.integration_key_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(PurgeCompanyKeysResponse { data: 0 });
        }

        let action =
            ActionPerformed::new(actor, "auth.company_purged", "company", actor.company_id())
                .after(json!({ "integration_keys": count }));
        let purged = self
            .integration_key_repository
            .purge_company(actor.company_id(), &action, &request.inbox)
            .await?;

        Ok(PurgeCompanyKeysResponse {
            data: if purged { count } else { 0 },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::integration_key_repository::FakeIntegrationKeyRepository;
    use crate::application::usecases::fixtures::{integration, key, owner};
    use crate::enterprise::entities::integration_key::IntegrationKey;

    fn request() -> PurgeCompanyKeysRequest {
        PurgeCompanyKeysRequest {
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "auth.CompanyPurged",
            },
        }
    }

    fn revoked(company_id: Uuid, name: &str) -> IntegrationKey {
        let mut key = key(company_id, name, &["ticket:create"]);
        key.revoke(Utc::now());
        key
    }

    #[tokio::test]
    async fn deletes_every_key_of_the_purged_company_revoked_ones_included() {
        let company_id = Uuid::now_v7();
        let active = key(company_id, "Balança", &["ticket:create"]);
        let old = revoked(company_id, "ERP");
        let foreign = key(Uuid::now_v7(), "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![
            active.clone(),
            old.clone(),
            foreign.clone(),
        ]));
        let request = request();
        let inbox = request.inbox;

        let purged = PurgeCompanyKeysUseCase::new(repository.clone())
            .handle(&Actor::system(None, company_id), request)
            .await
            .unwrap()
            .data;

        assert_eq!(purged, 2);
        assert!(repository.stored(active.id()).is_none());
        assert!(repository.stored(old.id()).is_none());
        assert!(repository.stored(foreign.id()).is_some());
        assert!(repository.inbox_contains(&inbox));
    }

    #[tokio::test]
    async fn records_one_action_with_only_the_count() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![
            key(company_id, "Balança", &["ticket:create"]),
            revoked(company_id, "ERP"),
        ]));

        PurgeCompanyKeysUseCase::new(repository.clone())
            .handle(&Actor::system(None, company_id), request())
            .await
            .unwrap();

        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        assert_eq!(action.action, "auth.company_purged");
        assert_eq!(action.entity, "company");
        assert_eq!(action.entity_id, company_id);
        assert_eq!(action.before, None);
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
        let again = PurgeCompanyKeysRequest { inbox: first.inbox };
        let usecase = PurgeCompanyKeysUseCase::new(repository.clone());
        usecase
            .handle(&Actor::system(None, company_id), first)
            .await
            .unwrap();

        let response = usecase
            .handle(&Actor::system(None, company_id), again)
            .await
            .unwrap();

        assert_eq!(response.data, 0);
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn without_keys_records_only_the_inbox_entry() {
        let repository = Arc::new(FakeIntegrationKeyRepository::default());
        let request = request();
        let inbox = request.inbox;

        let response = PurgeCompanyKeysUseCase::new(repository.clone())
            .handle(&Actor::system(None, Uuid::now_v7()), request)
            .await
            .unwrap();

        assert_eq!(response.data, 0);
        assert!(repository.inbox_contains(&inbox));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_purges_a_companys_keys() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        for actor in [
            owner(company_id),
            integration(company_id, &["integration_key:delete"]),
        ] {
            assert!(matches!(
                PurgeCompanyKeysUseCase::new(repository.clone())
                    .handle(&actor, request())
                    .await,
                Err(UseCaseError::Forbidden("system"))
            ));
        }
        assert!(repository.stored(stored.id()).is_some());
        assert!(repository.actions().is_empty());
    }
}
