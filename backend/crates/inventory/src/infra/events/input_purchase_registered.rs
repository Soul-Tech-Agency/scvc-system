use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, InputPurchaseRegistered,
};

use super::outcome_name;
use crate::application::usecases::movement::register_input_purchase_entries::{
    InputPurchaseItemInput, RegisterInputPurchaseEntriesRequest,
    RegisterInputPurchaseEntriesUseCase,
};

pub struct InputPurchaseRegisteredSubscriber {
    usecase: RegisterInputPurchaseEntriesUseCase,
}

impl InputPurchaseRegisteredSubscriber {
    pub fn new(usecase: RegisterInputPurchaseEntriesUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for InputPurchaseRegisteredSubscriber {
    fn name(&self) -> &'static str {
        "inventory.InputPurchaseRegistered"
    }

    fn event_type(&self) -> &'static str {
        InputPurchaseRegistered::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: InputPurchaseRegistered = event
            .decode()
            .map_err(|_| "could not decode the InputPurchaseRegistered payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RegisterInputPurchaseEntriesRequest {
                    input_purchase_id: payload.input_purchase_id,
                    input_receipt_id: payload.input_receipt_id,
                    occurred_at: payload.occurred_at,
                    items: payload
                        .items
                        .into_iter()
                        .map(|item| InputPurchaseItemInput {
                            product_id: item.product_id,
                            quantity: item.quantity,
                            cost: item.cost,
                        })
                        .collect(),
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
            "InputPurchaseRegistered handled"
        );
        Ok(())
    }
}
