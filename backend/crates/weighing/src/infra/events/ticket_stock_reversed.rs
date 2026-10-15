use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, TicketStockReversed,
};

use crate::application::usecases::ticket::apply_stock_result::{
    ApplyStockResultRequest, ApplyStockResultUseCase, StockResult,
};

pub struct TicketStockReversedSubscriber {
    usecase: ApplyStockResultUseCase,
}

impl TicketStockReversedSubscriber {
    pub fn new(usecase: ApplyStockResultUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for TicketStockReversedSubscriber {
    fn name(&self) -> &'static str {
        "weighing.TicketStockReversed"
    }

    fn event_type(&self) -> &'static str {
        TicketStockReversed::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: TicketStockReversed = event
            .decode()
            .map_err(|_| "could not decode the TicketStockReversed payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                ApplyStockResultRequest {
                    ticket_id: payload.ticket_id,
                    result: StockResult::Reversed,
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
            "TicketStockReversed handled"
        );
        Ok(())
    }
}
