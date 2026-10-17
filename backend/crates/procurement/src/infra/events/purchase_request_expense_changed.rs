use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, PurchaseRequestExpenseChanged,
};

use crate::application::usecases::purchase_request::record_expense::{
    RecordExpenseRequest, RecordExpenseUseCase,
};

pub struct PurchaseRequestExpenseChangedSubscriber {
    usecase: RecordExpenseUseCase,
}

impl PurchaseRequestExpenseChangedSubscriber {
    pub fn new(usecase: RecordExpenseUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for PurchaseRequestExpenseChangedSubscriber {
    fn name(&self) -> &'static str {
        "procurement.PurchaseRequestExpenseChanged"
    }

    fn event_type(&self) -> &'static str {
        PurchaseRequestExpenseChanged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: PurchaseRequestExpenseChanged = event
            .decode()
            .map_err(|_| "could not decode the PurchaseRequestExpenseChanged payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RecordExpenseRequest {
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                    purchase_request_id: payload.purchase_request_id,
                    origin: payload.origin,
                    origin_id: payload.origin_id,
                    amount: payload.amount,
                    recorded: payload.recorded,
                    occurred_at: event.occurred_at,
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            recorded = response.data.is_some(),
            "PurchaseRequestExpenseChanged handled"
        );
        Ok(())
    }
}
