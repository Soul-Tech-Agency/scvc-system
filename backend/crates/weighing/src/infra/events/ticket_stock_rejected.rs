use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, TicketStockRejected,
};

use crate::application::usecases::ticket::apply_stock_result::{
    ApplyStockResultRequest, ApplyStockResultUseCase, StockResult,
};

pub struct TicketStockRejectedSubscriber {
    usecase: ApplyStockResultUseCase,
}

impl TicketStockRejectedSubscriber {
    pub fn new(usecase: ApplyStockResultUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for TicketStockRejectedSubscriber {
    fn name(&self) -> &'static str {
        "weighing.TicketStockRejected"
    }

    fn event_type(&self) -> &'static str {
        TicketStockRejected::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: TicketStockRejected = event
            .decode()
            .map_err(|_| "could not decode the TicketStockRejected payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                ApplyStockResultRequest {
                    ticket_id: payload.ticket_id,
                    result: StockResult::Rejected { code: payload.code },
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
            "TicketStockRejected handled"
        );
        Ok(())
    }
}
