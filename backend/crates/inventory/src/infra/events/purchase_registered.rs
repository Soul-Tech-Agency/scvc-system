use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, PurchaseRegistered,
};

use crate::application::usecases::movement::register_purchase_transfer::{
    RegisterPurchaseTransferRequest, RegisterPurchaseTransferUseCase,
};

pub(crate) struct PurchaseRegisteredSubscriber {
    usecase: RegisterPurchaseTransferUseCase,
}

impl PurchaseRegisteredSubscriber {
    pub(crate) fn new(usecase: RegisterPurchaseTransferUseCase) -> Self {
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
        let payload = event
            .decode::<PurchaseRegistered>()
            .map_err(|_| "invalid PurchaseRegistered payload")?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RegisterPurchaseTransferRequest {
                    event: payload,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(
            event_id = %event.id,
            moved = response.data.is_some(),
            "PurchaseRegistered handled"
        );
        Ok(())
    }
}
