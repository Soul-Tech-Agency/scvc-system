use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, InputPurchaseRegistered,
};

use crate::application::usecases::movement::register_input_purchase_entries::{
    RegisterInputPurchaseEntriesRequest, RegisterInputPurchaseEntriesUseCase,
};

pub(crate) struct InputPurchaseRegisteredSubscriber {
    usecase: RegisterInputPurchaseEntriesUseCase,
}

impl InputPurchaseRegisteredSubscriber {
    pub(crate) fn new(usecase: RegisterInputPurchaseEntriesUseCase) -> Self {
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
        let payload = event
            .decode::<InputPurchaseRegistered>()
            .map_err(|_| "invalid InputPurchaseRegistered payload")?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RegisterInputPurchaseEntriesRequest {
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
            moved = !response.data.is_empty(),
            "InputPurchaseRegistered handled"
        );
        Ok(())
    }
}
