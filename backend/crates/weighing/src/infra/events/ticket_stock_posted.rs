use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, TicketStockPosted};

use crate::application::usecases::ticket::apply_stock_result::{
    ApplyStockResultRequest, ApplyStockResultUseCase, StockResult,
};

pub struct TicketStockPostedSubscriber {
    usecase: ApplyStockResultUseCase,
}

impl TicketStockPostedSubscriber {
    pub fn new(usecase: ApplyStockResultUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for TicketStockPostedSubscriber {
    fn name(&self) -> &'static str {
        "weighing.TicketStockPosted"
    }

    fn event_type(&self) -> &'static str {
        TicketStockPosted::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: TicketStockPosted = event
            .decode()
            .map_err(|_| "could not decode the TicketStockPosted payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                ApplyStockResultRequest {
                    ticket_id: payload.ticket_id,
                    result: StockResult::Posted {
                        movement_id: payload.movement_id,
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
            applied = response.data.is_some(),
            "TicketStockPosted handled"
        );
        Ok(())
    }
}
