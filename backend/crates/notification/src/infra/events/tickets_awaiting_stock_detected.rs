use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, TicketsAwaitingStockDetected,
};

use crate::application::usecases::delivery::send_alert::{SendAlertRequest, SendAlertUseCase};

pub(crate) struct TicketsAwaitingStockDetectedSubscriber {
    usecase: SendAlertUseCase,
}

impl TicketsAwaitingStockDetectedSubscriber {
    pub(crate) fn new(usecase: SendAlertUseCase) -> Self {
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
        let payload = event
            .decode::<TicketsAwaitingStockDetected>()
            .map_err(|_| "invalid TicketsAwaitingStockDetected payload")?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendAlertRequest {
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                    scale_name: payload.scale_name,
                    responsible_user_id: payload.responsible_user_id,
                    ticket_count: payload.ticket_count,
                },
            )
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
    use crate::application::gateways::fakes::FakeMessageGateway;
    use crate::application::ports::fakes::{FakeRecipients, Person};
    use crate::application::repositories::fakes::FakeDeliveries;
    use crate::application::usecases::delivery::Sender;

    fn subscriber(
        repository: &Arc<FakeDeliveries>,
        gateway: &Arc<FakeMessageGateway>,
        recipients: &Arc<FakeRecipients>,
    ) -> TicketsAwaitingStockDetectedSubscriber {
        TicketsAwaitingStockDetectedSubscriber::new(SendAlertUseCase::new(
            Sender::new(repository.clone(), gateway.clone(), "Armazém".into()),
            recipients.clone(),
        ))
    }

    fn event(company_id: Uuid, responsible_user_id: Uuid) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &TicketsAwaitingStockDetected {
                company_id,
                scale_id: Uuid::now_v7(),
                scale_name: "Entrada".into(),
                responsible_user_id,
                ticket_count: 2,
            },
        )
    }

    #[tokio::test]
    async fn alerts_the_responsible_of_the_events_company_once_per_event() {
        let repository = FakeDeliveries::new();
        let gateway = FakeMessageGateway::new();
        let recipients = FakeRecipients::new();
        let company_id = Uuid::now_v7();
        let responsible = Person::new("bia@example.com", "+5514988887777");
        recipients.add_member(company_id, responsible.clone());
        let event = event(company_id, responsible.user_id);
        let subscriber = subscriber(&repository, &gateway, &recipients);

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert!(sent[0].body.starts_with("Balança Entrada: 2 tickets estão"));
        let state = repository.state();
        assert_eq!(state.inbox.len(), 1);
        assert_eq!(
            state.inbox[0].subscriber,
            "notification.TicketsAwaitingStockDetected"
        );
        assert_eq!(state.inbox[0].event_id, event.id);
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload() {
        let mut event = event(Uuid::now_v7(), Uuid::now_v7());
        event.payload = serde_json::json!({ "scale": "x" });
        let subscriber = subscriber(
            &FakeDeliveries::new(),
            &FakeMessageGateway::new(),
            &FakeRecipients::new(),
        );

        assert!(subscriber.handle(&event).await.is_err());
    }

    #[test]
    fn subscribes_with_a_stable_name() {
        let subscriber = subscriber(
            &FakeDeliveries::new(),
            &FakeMessageGateway::new(),
            &FakeRecipients::new(),
        );

        assert_eq!(
            subscriber.name(),
            "notification.TicketsAwaitingStockDetected"
        );
        assert_eq!(subscriber.event_type(), "TicketsAwaitingStockDetected");
    }
}
