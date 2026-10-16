use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{
    CompanyPurgeConfirmed, Event, EventEnvelope, EventSubscriber, InboxEntry,
};

use crate::application::usecases::company::confirm_purge::{
    ConfirmCompanyPurgeRequest, ConfirmCompanyPurgeUseCase,
};

pub struct CompanyPurgeConfirmedSubscriber {
    usecase: ConfirmCompanyPurgeUseCase,
}

impl CompanyPurgeConfirmedSubscriber {
    pub fn new(usecase: ConfirmCompanyPurgeUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyPurgeConfirmedSubscriber {
    fn name(&self) -> &'static str {
        "party.CompanyPurgeConfirmed"
    }

    fn event_type(&self) -> &'static str {
        CompanyPurgeConfirmed::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: CompanyPurgeConfirmed = event
            .decode()
            .map_err(|_| "could not decode the CompanyPurgeConfirmed payload")?;

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                ConfirmCompanyPurgeRequest {
                    purge_request_id: payload.purge_request_id,
                    user_id: payload.user_id,
                    confirmed_at: event.occurred_at,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            scheduled = response.data.is_some(),
            "CompanyPurgeConfirmed handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::company_owned_by;
    use crate::enterprise::value_objects::company_purge_request::status::CompanyPurgeStatus;

    fn confirmed(purge_request_id: Uuid, user_id: Uuid) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &CompanyPurgeConfirmed {
                purge_request_id,
                user_id,
            },
        )
    }

    #[tokio::test]
    async fn schedules_the_request_of_the_event_and_records_the_inbox_entry() {
        let owner_id = Uuid::now_v7();
        let mut company = company_owned_by(owner_id);
        let request_id = company
            .request_purge(owner_id, Channel::Email)
            .unwrap()
            .id();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let subscriber = CompanyPurgeConfirmedSubscriber::new(ConfirmCompanyPurgeUseCase::new(
            repository.clone(),
        ));
        let mut event = confirmed(request_id, owner_id);
        event.occurred_at -= chrono::TimeDelta::minutes(5);

        subscriber.handle(&event).await.unwrap();

        let stored = repository.stored(company.id()).unwrap();
        let request = stored.purge_request().unwrap();
        assert_eq!(request.status(), CompanyPurgeStatus::Scheduled);
        assert_eq!(
            request.purge_at(),
            Some(event.occurred_at + chrono::TimeDelta::hours(24))
        );
        assert_eq!(
            repository.inbox(),
            [InboxEntry {
                event_id: event.id,
                subscriber: "party.CompanyPurgeConfirmed",
            }]
        );
    }

    #[tokio::test]
    async fn handles_only_company_purge_confirmed() {
        let subscriber = CompanyPurgeConfirmedSubscriber::new(ConfirmCompanyPurgeUseCase::new(
            Arc::new(FakeCompanyRepository::default()),
        ));

        assert_eq!(subscriber.event_type(), "CompanyPurgeConfirmed");
        assert_eq!(subscriber.name(), "party.CompanyPurgeConfirmed");
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let repository = Arc::new(FakeCompanyRepository::default());
        let subscriber = CompanyPurgeConfirmedSubscriber::new(ConfirmCompanyPurgeUseCase::new(
            repository.clone(),
        ));
        let mut event = confirmed(Uuid::now_v7(), Uuid::now_v7());
        event.payload = serde_json::json!({ "purge_request_id": "secret-value" });

        let error = subscriber.handle(&event).await.unwrap_err().to_string();

        assert_eq!(error, "could not decode the CompanyPurgeConfirmed payload");
        assert!(repository.inbox().is_empty());
    }
}
