use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, PurchaseRegistered,
};

use super::outcome_name;
use crate::application::usecases::movement::register_purchase_transfer::{
    RegisterPurchaseTransferRequest, RegisterPurchaseTransferUseCase,
};

pub struct PurchaseRegisteredSubscriber {
    usecase: RegisterPurchaseTransferUseCase,
}

impl PurchaseRegisteredSubscriber {
    pub fn new(usecase: RegisterPurchaseTransferUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for PurchaseRegisteredSubscriber {
    fn name(&self) -> &'static str {
        "inventory.PurchaseRegistered"
    }

    fn event_type(&self) -> &'static str {
        PurchaseRegistered::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: PurchaseRegistered = event
            .decode()
            .map_err(|_| "could not decode the PurchaseRegistered payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RegisterPurchaseTransferRequest {
                    purchase_id: payload.purchase_id,
                    producer_id: payload.producer_id,
                    product_id: payload.product_id,
                    harvest_id: payload.harvest_id,
                    quantity: payload.quantity,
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
            "PurchaseRegistered handled"
        );
        Ok(())
    }
}
