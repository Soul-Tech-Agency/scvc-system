use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, TicketRemovedAtScaleDetected,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_scale_removal_alert::{
    SendScaleRemovalAlertRequest, SendScaleRemovalAlertUseCase,
};

pub struct TicketRemovedAtScaleDetectedSubscriber {
    usecase: SendScaleRemovalAlertUseCase,
}

impl TicketRemovedAtScaleDetectedSubscriber {
    pub fn new(usecase: SendScaleRemovalAlertUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for TicketRemovedAtScaleDetectedSubscriber {
    fn name(&self) -> &'static str {
        "notification.TicketRemovedAtScaleDetected"
    }

    fn event_type(&self) -> &'static str {
        TicketRemovedAtScaleDetected::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: TicketRemovedAtScaleDetected = event
            .decode()
            .map_err(|_| "could not decode the TicketRemovedAtScaleDetected payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendScaleRemovalAlertRequest {
                    scale_name: payload.scale_name,
                    responsible_user_id: payload.responsible_user_id,
                    scale_code: payload.scale_code,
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
            "TicketRemovedAtScaleDetected handled"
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
    async fn tells_the_responsible_of_the_scale_in_the_event() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber =
            TicketRemovedAtScaleDetectedSubscriber::new(SendScaleRemovalAlertUseCase::new(
                repository.clone(),
                Arc::new(
                    FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]),
                ),
                gateway.clone(),
                "Safra".to_string(),
            ));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &TicketRemovedAtScaleDetected {
                company_id,
                scale_id: Uuid::now_v7(),
                scale_name: "Entrada".to_string(),
                responsible_user_id: ana.user_id,
                ticket_id: Uuid::now_v7(),
                scale_code: "48213".to_string(),
            },
        );

        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(
            sent[0].body,
            "O ticket 48213 da balança Entrada foi excluído na balança e continua no sistema."
        );
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.TicketRemovedAtScaleDetected",
        }));
    }

    #[tokio::test]
    async fn a_payload_it_cannot_read_is_an_error() {
        let subscriber =
            TicketRemovedAtScaleDetectedSubscriber::new(SendScaleRemovalAlertUseCase::new(
                Arc::new(FakeDeliveryRepository::default()),
                Arc::new(FakeRecipientDirectory::default()),
                Arc::new(FakeMessageGateway::default()),
                "Safra".to_string(),
            ));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::TicketsAwaitingStockDetected {
                company_id: Uuid::now_v7(),
                scale_id: Uuid::now_v7(),
                scale_name: "x".to_string(),
                responsible_user_id: Uuid::now_v7(),
                ticket_count: 1,
            },
        );

        assert!(subscriber.handle(&event).await.is_err());
    }
}
