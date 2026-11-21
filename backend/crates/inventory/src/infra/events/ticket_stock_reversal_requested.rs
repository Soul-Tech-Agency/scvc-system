use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, TicketStockReversalRequested,
};

use crate::application::usecases::movement::reverse_ticket_stock::{
    ReverseTicketStockRequest, ReverseTicketStockUseCase,
};

pub(crate) struct TicketStockReversalRequestedSubscriber {
    usecase: ReverseTicketStockUseCase,
}

impl TicketStockReversalRequestedSubscriber {
    pub(crate) fn new(usecase: ReverseTicketStockUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for TicketStockReversalRequestedSubscriber {
    fn name(&self) -> &'static str {
        "inventory.TicketStockReversalRequested"
    }

    fn event_type(&self) -> &'static str {
        TicketStockReversalRequested::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload = event
            .decode::<TicketStockReversalRequested>()
            .map_err(|_| "invalid TicketStockReversalRequested payload")?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                ReverseTicketStockRequest {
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
            "TicketStockReversalRequested handled"
        );
        Ok(())
    }
}
