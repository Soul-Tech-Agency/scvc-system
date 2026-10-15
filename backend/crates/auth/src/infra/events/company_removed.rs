use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{CompanyRemoved, Event, EventEnvelope, EventSubscriber, InboxEntry};

use crate::application::usecases::integration_key::revoke_of_company::{
    RevokeCompanyKeysRequest, RevokeCompanyKeysUseCase,
};

pub struct CompanyRemovedSubscriber {
    usecase: RevokeCompanyKeysUseCase,
}

impl CompanyRemovedSubscriber {
    pub fn new(usecase: RevokeCompanyKeysUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyRemovedSubscriber {
    fn name(&self) -> &'static str {
        "auth.CompanyRemoved"
    }

    fn event_type(&self) -> &'static str {
        CompanyRemoved::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: CompanyRemoved = event
            .decode()
            .map_err(|_| "could not decode the CompanyRemoved payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RevokeCompanyKeysRequest {
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            revoked = response.data.len(),
            "CompanyRemoved handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::Caller;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::integration_key_repository::FakeIntegrationKeyRepository;
    use crate::application::usecases::fixtures::key;

    #[tokio::test]
    async fn revokes_the_keys_of_the_removed_company() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));
        let subscriber =
            CompanyRemovedSubscriber::new(RevokeCompanyKeysUseCase::new(repository.clone()));
        let event = EventEnvelope::new(&Caller::system(None), &CompanyRemoved { company_id });

        subscriber.handle(&event).await.unwrap();

        assert!(
            repository
                .stored(stored.id())
                .unwrap()
                .revoked_at()
                .is_some()
        );
        assert!(repository.inbox_contains(&InboxEntry {
            event_id: event.id,
            subscriber: "auth.CompanyRemoved",
        }));
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let repository = Arc::new(FakeIntegrationKeyRepository::default());
        let subscriber =
            CompanyRemovedSubscriber::new(RevokeCompanyKeysUseCase::new(repository.clone()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &CompanyRemoved {
                company_id: Uuid::now_v7(),
            },
        );
        event.payload["company_id"] = serde_json::json!(11222333000181_i64);

        let error = subscriber.handle(&event).await.unwrap_err().to_string();

        assert!(!error.contains("11222333000181"), "{error}");
        assert!(!repository.inbox_contains(&InboxEntry {
            event_id: event.id,
            subscriber: "auth.CompanyRemoved",
        }));
    }
}
