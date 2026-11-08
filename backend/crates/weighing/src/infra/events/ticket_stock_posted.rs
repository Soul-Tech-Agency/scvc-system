use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, TicketStockPosted};

use crate::application::usecases::ticket::apply_stock_result::{
    ApplyStockResultRequest, ApplyStockResultUseCase, StockResult,
};
use crate::enterprise::value_objects::negative_balance::NegativeBalance;

/// The balance the posting left below zero, as `inventory` reported it. A
/// quantity that is not below zero breaks `inventory`'s contract; the ticket
/// is posted without the fact rather than left waiting.
fn negative_balance(payload: &TicketStockPosted) -> Option<NegativeBalance> {
    let reported = payload.negative_balance?;
    match NegativeBalance::new(reported.harvest_id, reported.quantity) {
        Ok(balance) => Some(balance),
        Err(_) => {
            tracing::warn!(
                ticket_id = %payload.ticket_id,
                "TicketStockPosted carried a negative balance that is not below zero"
            );
            None
        }
    }
}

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
                        negative_balance: negative_balance(&payload),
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
