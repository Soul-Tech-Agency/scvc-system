use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    CompanyPurgeCanceled, Event, EventEnvelope, EventSubscriber, InboxEntry,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_company_purge_canceled::{
    SendCompanyPurgeCanceledRequest, SendCompanyPurgeCanceledUseCase,
};

pub struct CompanyPurgeCanceledSubscriber {
    usecase: SendCompanyPurgeCanceledUseCase,
}

impl CompanyPurgeCanceledSubscriber {
    pub fn new(usecase: SendCompanyPurgeCanceledUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyPurgeCanceledSubscriber {
    fn name(&self) -> &'static str {
        "notification.CompanyPurgeCanceled"
    }

    fn event_type(&self) -> &'static str {
        CompanyPurgeCanceled::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: CompanyPurgeCanceled = event
            .decode()
            .map_err(|_| "could not decode the CompanyPurgeCanceled payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendCompanyPurgeCanceledRequest {
                    company_name: payload.company_name,
                    canceled_by: payload.canceled_by,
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
            "CompanyPurgeCanceled handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::Caller;
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{ana, owner};

    #[tokio::test]
    async fn tells_the_owners_of_the_company_in_the_event() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = CompanyPurgeCanceledSubscriber::new(SendCompanyPurgeCanceledUseCase::new(
            repository.clone(),
            Arc::new(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)])),
            gateway.clone(),
            "Safra".to_string(),
        ));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &CompanyPurgeCanceled {
                company_id,
                company_name: "Fazenda Santa Rita".to_string(),
                canceled_by: Some(ana.user_id),
            },
        );

        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 2);
        assert!(sent[0].body.starts_with("Ana cancelou o pedido"));
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.CompanyPurgeCanceled",
        }));
    }
}
