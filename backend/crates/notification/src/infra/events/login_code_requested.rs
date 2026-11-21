use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, LoginCodeRequested,
};

use crate::application::usecases::delivery::send_code::{SendCodeRequest, SendCodeUseCase};

pub(crate) struct LoginCodeRequestedSubscriber {
    usecase: SendCodeUseCase,
}

impl LoginCodeRequestedSubscriber {
    pub(crate) fn new(usecase: SendCodeUseCase) -> Self {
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
        let payload = event
            .decode::<LoginCodeRequested>()
            .map_err(|_| "invalid LoginCodeRequested payload")?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                SendCodeRequest {
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                    user_id: payload.user_id,
                    purpose: payload.purpose,
                    channel: payload.channel,
                    destination: payload.destination,
                    code: payload.code,
                    expires_at: payload.expires_at,
                },
            )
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
    use chrono::{Duration, Utc};
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::FakeMessageGateway;
    use crate::application::repositories::fakes::FakeDeliveries;
    use crate::application::usecases::delivery::Sender;

    fn event(expires_in: Duration) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &LoginCodeRequested {
                user_id: Uuid::now_v7(),
                purpose: LoginCodePurpose::SignUp,
                channel: Channel::WhatsApp,
                destination: "+5514999999999".into(),
                code: "654321".into(),
                expires_at: Utc::now() + expires_in,
            },
        )
    }

    fn subscriber(
        repository: &std::sync::Arc<FakeDeliveries>,
        gateway: &std::sync::Arc<FakeMessageGateway>,
    ) -> LoginCodeRequestedSubscriber {
        LoginCodeRequestedSubscriber::new(SendCodeUseCase::new(Sender::new(
            repository.clone(),
            gateway.clone(),
            "Armazém".into(),
        )))
    }

    #[tokio::test]
    async fn sends_the_code_once_per_event() {
        let repository = FakeDeliveries::new();
        let gateway = FakeMessageGateway::new();
        let subscriber = subscriber(&repository, &gateway);
        let event = event(Duration::minutes(10));

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].body.starts_with("654321 é o seu código"));
        assert_eq!(
            repository.state().inbox[0].subscriber,
            "notification.LoginCodeRequested"
        );
        assert_eq!(repository.state().inbox[0].event_id, event.id);
    }

    #[tokio::test]
    async fn an_expired_code_is_dropped_without_error() {
        let repository = FakeDeliveries::new();
        let gateway = FakeMessageGateway::new();

        subscriber(&repository, &gateway)
            .handle(&event(-Duration::seconds(1)))
            .await
            .unwrap();

        assert!(gateway.sent().is_empty());
        assert!(repository.state().inbox.is_empty());
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload() {
        let repository = FakeDeliveries::new();
        let gateway = FakeMessageGateway::new();
        let mut event = event(Duration::minutes(10));
        event.payload = serde_json::json!({ "user": "x" });

        assert!(
            subscriber(&repository, &gateway)
                .handle(&event)
                .await
                .is_err()
        );
    }

    #[test]
    fn subscribes_with_a_stable_name() {
        let subscriber = subscriber(&FakeDeliveries::new(), &FakeMessageGateway::new());

        assert_eq!(subscriber.name(), "notification.LoginCodeRequested");
        assert_eq!(subscriber.event_type(), "LoginCodeRequested");
    }
}
