use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, TicketStockRequested,
};

use super::outcome_name;
use crate::application::usecases::movement::post_ticket_stock::{
    PostTicketStockRequest, PostTicketStockUseCase,
};

pub struct TicketStockRequestedSubscriber {
    usecase: PostTicketStockUseCase,
}

impl TicketStockRequestedSubscriber {
    pub fn new(usecase: PostTicketStockUseCase) -> Self {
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
        let payload: TicketStockRequested = event
            .decode()
            .map_err(|_| "could not decode the TicketStockRequested payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                PostTicketStockRequest {
                    ticket_id: payload.ticket_id,
                    kind: payload.kind,
                    product_id: payload.product_id,
                    owner_id: payload.owner_id,
                    counterparty_id: payload.counterparty_id,
                    harvest_id: payload.harvest_id,
                    without_harvest: payload.without_harvest,
                    quantity_grams: payload.quantity_grams,
                    impurity_grams: payload.impurity_grams,
                    occurred_at: payload.occurred_at,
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
            "TicketStockRequested handled"
        );
        Ok(())
    }
}
