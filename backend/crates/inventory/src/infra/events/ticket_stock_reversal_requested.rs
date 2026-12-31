use async_trait::async_trait;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, TicketStockReversalRequested,
};
use shared_kernel::{Actor, CallerKind};

use super::outcome_name;
use crate::application::usecases::movement::reverse_ticket_stock::{
    ReverseTicketStockRequest, ReverseTicketStockUseCase,
};

pub struct TicketStockReversalRequestedSubscriber {
    usecase: ReverseTicketStockUseCase,
}

impl TicketStockReversalRequestedSubscriber {
    pub fn new(usecase: ReverseTicketStockUseCase) -> Self {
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
        let payload: TicketStockReversalRequested = event
            .decode()
            .map_err(|_| "could not decode the TicketStockReversalRequested payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                ReverseTicketStockRequest {
                    ticket_id: payload.ticket_id,
                    movement_id: payload.movement_id,
                    residue_movement_id: payload.residue_movement_id,
                    asked: match event.actor {
                        CallerKind::User(user_id) => Some((user_id, event.occurred_at)),
                        _ => None,
                    },
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            outcome = outcome_name(&response.data),
            "TicketStockReversalRequested handled"
        );
        Ok(())
    }
}
