use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, TicketStockRequested,
};

use crate::application::usecases::movement::post_ticket_stock::{
    PostTicketStockRequest, PostTicketStockUseCase,
};

pub(crate) struct TicketStockRequestedSubscriber {
    usecase: PostTicketStockUseCase,
}

impl TicketStockRequestedSubscriber {
    pub(crate) fn new(usecase: PostTicketStockUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for TicketStockRequestedSubscriber {
    fn name(&self) -> &'static str {
        "inventory.TicketStockRequested"
    }

    fn event_type(&self) -> &'static str {
        TicketStockRequested::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload = event
            .decode::<TicketStockRequested>()
            .map_err(|_| "invalid TicketStockRequested payload")?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                PostTicketStockRequest {
                    event: payload,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(
            event_id = %event.id,
            moved = response.data.is_some(),
            "TicketStockRequested handled"
        );
        Ok(())
    }
}
