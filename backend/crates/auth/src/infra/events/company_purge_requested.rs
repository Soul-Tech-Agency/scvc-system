use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{
    CompanyPurgeRequested, Event, EventEnvelope, EventSubscriber, InboxEntry,
};

use crate::application::usecases::login_code::send_company_purge_code::{
    SendCompanyPurgeCodeRequest, SendCompanyPurgeCodeUseCase,
};
use crate::infra::{Settings, log_code};

pub struct CompanyPurgeRequestedSubscriber {
    usecase: SendCompanyPurgeCodeUseCase,
    settings: Settings,
}

impl CompanyPurgeRequestedSubscriber {
    pub fn new(usecase: SendCompanyPurgeCodeUseCase, settings: Settings) -> Self {
        Self { usecase, settings }
    }
}

#[async_trait]
impl EventSubscriber for CompanyPurgeRequestedSubscriber {
    fn name(&self) -> &'static str {
        "auth.CompanyPurgeRequested"
    }

    fn event_type(&self) -> &'static str {
        CompanyPurgeRequested::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: CompanyPurgeRequested = event
            .decode()
            .map_err(|_| "could not decode the CompanyPurgeRequested payload")?;

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                SendCompanyPurgeCodeRequest {
                    purge_request_id: payload.purge_request_id,
                    user_id: payload.user_id,
                    channel: payload.channel,
                    destination: payload.destination,
                    requested_at: event.occurred_at,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        log_code(&self.settings, response.data.as_ref());

        tracing::debug!(
            event_id = %event.id,
            sent = response.data.is_some(),
            "CompanyPurgeRequested handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::events::LoginCodeRequested;
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;

    fn subscriber(repository: &Arc<FakeLoginCodeRepository>) -> CompanyPurgeRequestedSubscriber {
        let secret = CodeSecret::new(&[7; 32]).unwrap();
        CompanyPurgeRequestedSubscriber::new(
            SendCompanyPurgeCodeUseCase::new(repository.clone(), secret.clone()),
            Settings {
                code_secret: secret,
                log_codes: false,
            },
        )
    }

    fn requested(channel: Channel, destination: &str) -> (EventEnvelope, CompanyPurgeRequested) {
        let payload = CompanyPurgeRequested {
            purge_request_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            channel,
            destination: destination.to_string(),
        };
        (
            EventEnvelope::new(&Caller::system(Some(Uuid::now_v7())), &payload),
            payload,
        )
    }

    #[tokio::test]
    async fn ac1_sends_a_company_purge_code_to_the_owners_email_and_records_the_inbox_entry() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let (envelope, payload) = requested(Channel::Email, "ana@example.com");

        subscriber(&repository).handle(&envelope).await.unwrap();

        let event: LoginCodeRequested = repository.events()[0].decode().unwrap();
        assert_eq!(event.user_id, payload.user_id);
        assert_eq!(event.purpose, LoginCodePurpose::CompanyPurge);
        assert_eq!(event.channel, Channel::Email);
        assert_eq!(event.destination, "ana@example.com");
        let stored = &repository.all()[0];
        assert_eq!(stored.purge_request_id(), Some(payload.purge_request_id));
        assert_eq!(stored.user_id(), payload.user_id);
        assert!(repository.inbox_contains(&InboxEntry {
            event_id: envelope.id,
            subscriber: "auth.CompanyPurgeRequested",
        }));
    }

    #[tokio::test]
    async fn sends_the_code_by_whatsapp_when_the_owner_chose_it() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let (envelope, _) = requested(Channel::WhatsApp, "+5514999999999");

        subscriber(&repository).handle(&envelope).await.unwrap();

        let event: LoginCodeRequested = repository.events()[0].decode().unwrap();
        assert_eq!(event.channel, Channel::WhatsApp);
        assert_eq!(event.destination, "+5514999999999");
    }

    #[tokio::test]
    async fn the_code_dates_from_when_the_purge_was_asked() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let (mut envelope, _) = requested(Channel::Email, "ana@example.com");
        envelope.occurred_at -= chrono::TimeDelta::seconds(30);

        subscriber(&repository).handle(&envelope).await.unwrap();

        assert_eq!(repository.all()[0].created_at(), envelope.occurred_at);
    }

    #[tokio::test]
    async fn an_event_delivered_twice_sends_one_code() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let (envelope, _) = requested(Channel::Email, "ana@example.com");
        let subscriber = subscriber(&repository);

        subscriber.handle(&envelope).await.unwrap();
        subscriber.handle(&envelope).await.unwrap();

        assert_eq!(repository.all().len(), 1);
        assert_eq!(repository.events().len(), 1);
    }

    #[tokio::test]
    async fn handles_only_company_purge_requested() {
        let subscriber = subscriber(&Arc::new(FakeLoginCodeRepository::default()));

        assert_eq!(subscriber.event_type(), "CompanyPurgeRequested");
        assert_eq!(subscriber.name(), "auth.CompanyPurgeRequested");
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let (mut envelope, _) = requested(Channel::WhatsApp, "+5514999999999");
        envelope.payload["destination"] = serde_json::json!(5514999999999_i64);

        let error = subscriber(&repository)
            .handle(&envelope)
            .await
            .unwrap_err()
            .to_string();

        assert_eq!(error, "could not decode the CompanyPurgeRequested payload");
        assert!(!error.contains("5514999999999"), "{error}");
        assert!(repository.all().is_empty());
    }
}
