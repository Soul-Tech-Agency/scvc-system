use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, ScaleAutoReversalsSummarized,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_scale_notice::{
    ScaleNotice, SendScaleNoticeRequest, SendScaleNoticeUseCase,
};

pub struct ScaleAutoReversalsSummarizedSubscriber {
    usecase: SendScaleNoticeUseCase,
}

impl ScaleAutoReversalsSummarizedSubscriber {
    pub fn new(usecase: SendScaleNoticeUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for ScaleAutoReversalsSummarizedSubscriber {
    fn name(&self) -> &'static str {
        "notification.ScaleAutoReversalsSummarized"
    }

    fn event_type(&self) -> &'static str {
        ScaleAutoReversalsSummarized::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: ScaleAutoReversalsSummarized = event
            .decode()
            .map_err(|_| "could not decode the ScaleAutoReversalsSummarized payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendScaleNoticeRequest {
                    notice: ScaleNotice::AutoReversalsSummarized {
                        scale_name: payload.scale_name,
                        responsible_user_id: payload.responsible_user_id,
                        day: payload.day,
                        ticket_count: payload.ticket_count,
                        scale_codes: payload.scale_codes,
                    },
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
            "ScaleAutoReversalsSummarized handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::Caller;
    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{ana, bruno, member, owner};

    #[tokio::test]
    async fn sends_the_notice_once_and_records_the_inbox_entry() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = ScaleAutoReversalsSummarizedSubscriber::new(SendScaleNoticeUseCase::new(
            repository.clone(),
            Arc::new(
                FakeRecipientDirectory::default()
                    .with_members(company_id, vec![member(&ana), owner(&bruno)]),
            ),
            gateway.clone(),
            "Safra".to_string(),
        ));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &ScaleAutoReversalsSummarized {
                company_id,
                scale_id: Uuid::now_v7(),
                scale_name: "Entrada".to_string(),
                responsible_user_id: ana.user_id,
                day: "2026-12-13".parse().unwrap(),
                ticket_count: 2,
                scale_codes: vec!["1148".to_string(), "1149".to_string()],
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(sent[0].destination, "+5514999999999");
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.ScaleAutoReversalsSummarized",
        }));
    }

    #[tokio::test]
    async fn fails_on_a_payload_it_cannot_decode() {
        let subscriber = ScaleAutoReversalsSummarizedSubscriber::new(SendScaleNoticeUseCase::new(
            Arc::new(FakeDeliveryRepository::default()),
            Arc::new(FakeRecipientDirectory::default()),
            Arc::new(FakeMessageGateway::default()),
            "Safra".to_string(),
        ));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &ScaleAutoReversalsSummarized {
                company_id: Uuid::now_v7(),
                scale_id: Uuid::now_v7(),
                scale_name: "Entrada".to_string(),
                responsible_user_id: Uuid::now_v7(),
                day: "2026-12-13".parse().unwrap(),
                ticket_count: 2,
                scale_codes: vec!["1148".to_string(), "1149".to_string()],
            },
        );
        event.payload = serde_json::json!({ "unexpected": true });

        assert!(subscriber.handle(&event).await.is_err());
    }
}
