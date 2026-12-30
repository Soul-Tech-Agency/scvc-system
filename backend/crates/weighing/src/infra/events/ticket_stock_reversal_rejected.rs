use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, TicketStockReversalRejected,
};

use crate::application::usecases::ticket::apply_stock_result::{
    ApplyStockResultRequest, ApplyStockResultUseCase, StockResult,
};

pub struct TicketStockReversalRejectedSubscriber {
    usecase: ApplyStockResultUseCase,
}

impl TicketStockReversalRejectedSubscriber {
    pub fn new(usecase: ApplyStockResultUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for TicketStockReversalRejectedSubscriber {
    fn name(&self) -> &'static str {
        "weighing.TicketStockReversalRejected"
    }

    fn event_type(&self) -> &'static str {
        TicketStockReversalRejected::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: TicketStockReversalRejected = event
            .decode()
            .map_err(|_| "could not decode the TicketStockReversalRejected payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                ApplyStockResultRequest {
                    ticket_id: payload.ticket_id,
                    result: StockResult::ReversalRejected {
                        code: payload.code,
                        title_id: payload.title_id,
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
            "TicketStockReversalRejected handled"
        );
        Ok(())
    }
}
