use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{CompanyPurged, Event, EventEnvelope, EventSubscriber, InboxEntry};

use crate::application::usecases::integration_key::purge_of_company::{
    PurgeCompanyKeysRequest, PurgeCompanyKeysUseCase,
};

pub struct CompanyPurgedSubscriber {
    usecase: PurgeCompanyKeysUseCase,
}

impl CompanyPurgedSubscriber {
    pub fn new(usecase: PurgeCompanyKeysUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyPurgedSubscriber {
    fn name(&self) -> &'static str {
        "auth.CompanyPurged"
    }

    fn event_type(&self) -> &'static str {
        CompanyPurged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: CompanyPurged = event
            .decode()
            .map_err(|_| "could not decode the CompanyPurged payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                PurgeCompanyKeysRequest {
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            purged = response.data,
            "CompanyPurged handled"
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

    fn subscriber(repository: &Arc<FakeIntegrationKeyRepository>) -> CompanyPurgedSubscriber {
        CompanyPurgedSubscriber::new(PurgeCompanyKeysUseCase::new(repository.clone()))
    }

    #[tokio::test]
    async fn deletes_the_keys_of_the_purged_company_and_records_the_inbox_entry() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        let foreign = key(Uuid::now_v7(), "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![
            stored.clone(),
            foreign.clone(),
        ]));
        let event = EventEnvelope::new(&Caller::system(None), &CompanyPurged { company_id });

        subscriber(&repository).handle(&event).await.unwrap();

        assert!(repository.stored(stored.id()).is_none());
        assert!(repository.stored(foreign.id()).is_some());
        assert!(repository.inbox_contains(&InboxEntry {
            event_id: event.id,
            subscriber: "auth.CompanyPurged",
        }));
    }

    #[tokio::test]
    async fn an_event_delivered_twice_records_one_action() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![key(
            company_id,
            "Balança",
            &["ticket:create"],
        )]));
        let event = EventEnvelope::new(&Caller::system(None), &CompanyPurged { company_id });
        let subscriber = subscriber(&repository);

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn handles_only_company_purged() {
        let subscriber = subscriber(&Arc::new(FakeIntegrationKeyRepository::default()));

        assert_eq!(subscriber.event_type(), "CompanyPurged");
        assert_eq!(subscriber.name(), "auth.CompanyPurged");
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));
        let mut event = EventEnvelope::new(&Caller::system(None), &CompanyPurged { company_id });
        event.payload["company_id"] = serde_json::json!(11222333000181_i64);

        let error = subscriber(&repository)
            .handle(&event)
            .await
            .unwrap_err()
            .to_string();

        assert_eq!(error, "could not decode the CompanyPurged payload");
        assert!(!error.contains("11222333000181"), "{error}");
        assert!(repository.stored(stored.id()).is_some());
        assert!(!repository.inbox_contains(&InboxEntry {
            event_id: event.id,
            subscriber: "auth.CompanyPurged",
        }));
    }
}
