use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, TicketsAwaitingStockDetected,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_alert::{SendAlertRequest, SendAlertUseCase};

pub struct TicketsAwaitingStockDetectedSubscriber {
    usecase: SendAlertUseCase,
}

impl TicketsAwaitingStockDetectedSubscriber {
    pub fn new(usecase: SendAlertUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for TicketsAwaitingStockDetectedSubscriber {
    fn name(&self) -> &'static str {
        "notification.TicketsAwaitingStockDetected"
    }

    fn event_type(&self) -> &'static str {
        TicketsAwaitingStockDetected::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: TicketsAwaitingStockDetected = event
            .decode()
            .map_err(|_| "could not decode the TicketsAwaitingStockDetected payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendAlertRequest {
                    scale_name: payload.scale_name,
                    responsible_user_id: payload.responsible_user_id,
                    ticket_count: payload.ticket_count,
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
            "TicketsAwaitingStockDetected handled"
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
    use crate::application::usecases::delivery::fixtures::{ana, member};

    #[tokio::test]
    async fn alerts_the_responsible_of_the_scale_in_the_event() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = TicketsAwaitingStockDetectedSubscriber::new(SendAlertUseCase::new(
            repository.clone(),
            Arc::new(
                FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]),
            ),
            gateway.clone(),
            "Safra".to_string(),
        ));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &TicketsAwaitingStockDetected {
                company_id,
                scale_id: Uuid::now_v7(),
                scale_name: "Entrada".to_string(),
                responsible_user_id: ana.user_id,
                ticket_count: 1,
            },
        );

        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert!(sent[0].body.starts_with("Balança Entrada: 1 ticket está"));
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.TicketsAwaitingStockDetected",
        }));
    }
}
