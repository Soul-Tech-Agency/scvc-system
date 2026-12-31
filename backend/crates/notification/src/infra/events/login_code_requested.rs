use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, LoginCodeRequested,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_code::{SendCodeRequest, SendCodeUseCase};

pub struct LoginCodeRequestedSubscriber {
    usecase: SendCodeUseCase,
}

impl LoginCodeRequestedSubscriber {
    pub fn new(usecase: SendCodeUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for LoginCodeRequestedSubscriber {
    fn name(&self) -> &'static str {
        "notification.LoginCodeRequested"
    }

    fn event_type(&self) -> &'static str {
        LoginCodeRequested::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: LoginCodeRequested = event
            .decode()
            .map_err(|_| "could not decode the LoginCodeRequested payload")?;

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                SendCodeRequest {
                    user_id: payload.user_id,
                    purpose: payload.purpose,
                    channel: payload.channel,
                    destination: payload.destination,
                    code: payload.code,
                    expires_at: payload.expires_at,
                    retried: event.attempts > 0,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .instrument(span(self.name(), event))
            .await?;

        tracing::debug!(
            event_id = %event.id,
            deliveries = response.data.len(),
            "LoginCodeRequested handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{TimeDelta, Utc};
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::gateways::message_gateway::SendFailure;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::enterprise::value_objects::delivery::template::Template;

    fn subscriber(
        repository: &Arc<FakeDeliveryRepository>,
        gateway: &Arc<FakeMessageGateway>,
    ) -> LoginCodeRequestedSubscriber {
        LoginCodeRequestedSubscriber::new(SendCodeUseCase::new(
            repository.clone(),
            gateway.clone(),
            "Safra".to_string(),
        ))
    }

    fn requested(expires_in: TimeDelta) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &LoginCodeRequested {
                user_id: Uuid::now_v7(),
                purpose: LoginCodePurpose::ContactChange,
                channel: Channel::WhatsApp,
                destination: "+5514999999999".to_string(),
                code: "654321".to_string(),
                expires_at: Utc::now() + expires_in,
            },
        )
    }

    #[tokio::test]
    async fn sends_the_code_of_the_event_and_records_the_inbox_entry() {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let event = requested(TimeDelta::minutes(10));

        subscriber(&repository, &gateway)
            .handle(&event)
            .await
            .unwrap();

        let sent = gateway.sent();
        assert_eq!(sent[0].template, Template::ContactChangeCode);
        assert_eq!(sent[0].destination, "+5514999999999");
        assert!(sent[0].body.starts_with("654321 é o seu código"));
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.LoginCodeRequested",
        }));
    }

    #[tokio::test]
    async fn a_refusal_ends_the_event_only_after_a_try_that_failed() {
        for attempts in [0, 1] {
            let repository = Arc::new(FakeDeliveryRepository::default());
            let gateway = Arc::new(FakeMessageGateway::failing_with(
                SendFailure::Refused,
                &["+5514999999999"],
            ));
            let event = EventEnvelope {
                attempts,
                ..requested(TimeDelta::minutes(10))
            };

            let handled = subscriber(&repository, &gateway).handle(&event).await;

            assert_eq!(handled.is_ok(), attempts > 0, "{attempts}");
        }
    }

    #[tokio::test]
    async fn ignores_an_expired_code() {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());

        subscriber(&repository, &gateway)
            .handle(&requested(TimeDelta::minutes(-1)))
            .await
            .unwrap();

        assert!(gateway.sent().is_empty());
        assert!(repository.all().is_empty());
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_is_an_error_that_does_not_show_the_payload() {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let mut event = requested(TimeDelta::minutes(10));
        event.payload["code"] = serde_json::json!(654321);

        let error = subscriber(&repository, &gateway)
            .handle(&event)
            .await
            .unwrap_err();

        assert!(!error.to_string().contains("654321"));
        assert!(gateway.sent().is_empty());
    }
}
