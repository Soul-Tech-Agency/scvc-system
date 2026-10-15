use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{
    ContactChangeRequested, Event, EventEnvelope, EventSubscriber, InboxEntry,
};

use crate::application::usecases::login_code::send_contact_change_code::{
    SendContactChangeCodeRequest, SendContactChangeCodeUseCase,
};
use crate::infra::{Settings, log_code};

pub struct ContactChangeRequestedSubscriber {
    usecase: SendContactChangeCodeUseCase,
    settings: Settings,
}

impl ContactChangeRequestedSubscriber {
    pub fn new(usecase: SendContactChangeCodeUseCase, settings: Settings) -> Self {
        Self { usecase, settings }
    }
}

#[async_trait]
impl EventSubscriber for ContactChangeRequestedSubscriber {
    fn name(&self) -> &'static str {
        "auth.ContactChangeRequested"
    }

    fn event_type(&self) -> &'static str {
        ContactChangeRequested::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: ContactChangeRequested = event
            .decode()
            .map_err(|_| "could not decode the ContactChangeRequested payload")?;

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                SendContactChangeCodeRequest {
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
            "ContactChangeRequested handled"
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

    fn subscriber(repository: &Arc<FakeLoginCodeRepository>) -> ContactChangeRequestedSubscriber {
        let secret = CodeSecret::new(&[7; 32]).unwrap();
        ContactChangeRequestedSubscriber::new(
            SendContactChangeCodeUseCase::new(repository.clone(), secret.clone()),
            Settings {
                code_secret: secret,
                log_codes: false,
            },
        )
    }

    fn requested(channel: Channel, destination: &str) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &ContactChangeRequested {
                user_id: Uuid::now_v7(),
                channel,
                destination: destination.to_string(),
            },
        )
    }

    #[tokio::test]
    async fn sends_a_contact_change_code_to_the_new_contact_and_records_the_inbox_entry() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let envelope = requested(Channel::WhatsApp, "+5514977776666");

        subscriber(&repository).handle(&envelope).await.unwrap();

        let event: LoginCodeRequested = repository.events()[0].decode().unwrap();
        assert_eq!(event.purpose, LoginCodePurpose::ContactChange);
        assert_eq!(event.channel, Channel::WhatsApp);
        assert_eq!(event.destination, "+5514977776666");
        assert!(repository.inbox_contains(&InboxEntry {
            event_id: envelope.id,
            subscriber: "auth.ContactChangeRequested",
        }));
    }

    #[tokio::test]
    async fn the_code_dates_from_when_the_change_was_asked() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let mut envelope = requested(Channel::Email, "nova@example.com");
        envelope.occurred_at -= chrono::TimeDelta::seconds(30);

        subscriber(&repository).handle(&envelope).await.unwrap();

        assert_eq!(repository.all()[0].created_at(), envelope.occurred_at);
    }

    #[tokio::test]
    async fn handles_only_contact_change_requested() {
        let subscriber = subscriber(&Arc::new(FakeLoginCodeRepository::default()));

        assert_eq!(subscriber.event_type(), "ContactChangeRequested");
        assert_eq!(subscriber.name(), "auth.ContactChangeRequested");
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let mut envelope = requested(Channel::WhatsApp, "+5514977776666");
        envelope.payload["destination"] = serde_json::json!(5514977776666_i64);

        let error = subscriber(&repository)
            .handle(&envelope)
            .await
            .unwrap_err()
            .to_string();

        assert!(!error.contains("5514977776666"), "{error}");
        assert!(repository.all().is_empty());
    }
}
