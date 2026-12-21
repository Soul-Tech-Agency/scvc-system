use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, TicketAwaitingLinkDetected,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_awaiting_link_alert::{
    SendAwaitingLinkAlertRequest, SendAwaitingLinkAlertUseCase,
};
use crate::enterprise::value_objects::delivery::awaiting_link::{
    MissingProducer, MissingProduct, Personal,
};

pub struct TicketAwaitingLinkDetectedSubscriber {
    usecase: SendAwaitingLinkAlertUseCase,
}

impl TicketAwaitingLinkDetectedSubscriber {
    pub fn new(usecase: SendAwaitingLinkAlertUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for TicketAwaitingLinkDetectedSubscriber {
    fn name(&self) -> &'static str {
        "notification.TicketAwaitingLinkDetected"
    }

    fn event_type(&self) -> &'static str {
        TicketAwaitingLinkDetected::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: TicketAwaitingLinkDetected = event
            .decode()
            .map_err(|_| "could not decode the TicketAwaitingLinkDetected payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendAwaitingLinkAlertRequest {
                    scale_id: payload.scale_id,
                    scale_name: payload.scale_name,
                    responsible_user_id: payload.responsible_user_id,
                    scale_code: payload.scale_code,
                    second_weighing_at: payload.second_weighing_at,
                    producer_name: payload.producer_name,
                    missing_product: payload.missing_product.map(|product| MissingProduct {
                        code: product.code,
                        name: product.name,
                    }),
                    missing_producer: payload.missing_producer.map(|producer| MissingProducer {
                        code: producer.code.map(Personal::new),
                    }),
                    held: payload.held,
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
            "TicketAwaitingLinkDetected handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::Caller;
    use shared_kernel::events::{
        MissingProducer as EventMissingProducer, MissingProduct as EventMissingProduct,
    };
    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{ana, member};

    #[tokio::test]
    async fn alerts_the_responsible_of_the_scale_in_the_event() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber =
            TicketAwaitingLinkDetectedSubscriber::new(SendAwaitingLinkAlertUseCase::new(
                repository.clone(),
                Arc::new(
                    FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]),
                ),
                gateway.clone(),
                "Safra".to_string(),
                "https://app.example.com".to_string(),
            ));
        let scale_id = Uuid::now_v7();
        let event = EventEnvelope::new(
            &Caller::system(None),
            &TicketAwaitingLinkDetected {
                owner_to_confirm: false,
                company_id,
                scale_id,
                scale_name: "Entrada".to_string(),
                responsible_user_id: ana.user_id,
                ticket_id: Uuid::now_v7(),
                scale_code: "4512".to_string(),
                second_weighing_at: "2026-10-30T15:05:00Z".parse().unwrap(),
                producer_name: Some("João da Silva".to_string()),
                missing_product: Some(EventMissingProduct {
                    code: "SOJA01".to_string(),
                    name: None,
                }),
                missing_producer: Some(EventMissingProducer {
                    code: Some("123".to_string()),
                }),
                held: true,
            },
        );

        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert!(sent[0].body.contains("produtor João da Silva"));
        assert!(
            sent[0]
                .body
                .contains("produto (código SOJA01) e produtor (código 123)")
        );
        assert!(sent[0].body.contains("durante a noite"));
        assert!(sent[0].body.contains(&format!("balanca={scale_id}")));
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.TicketAwaitingLinkDetected",
        }));
    }
}
