use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, InputPurchaseOpenedFromNote,
};

use crate::application::usecases::invoice::link_purchase::{
    LinkPurchaseRequest, LinkPurchaseUseCase,
};
use crate::enterprise::value_objects::invoice::InvoiceOperation;

pub struct InputPurchaseOpenedFromNoteSubscriber {
    usecase: LinkPurchaseUseCase,
}

impl InputPurchaseOpenedFromNoteSubscriber {
    pub fn new(usecase: LinkPurchaseUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for InputPurchaseOpenedFromNoteSubscriber {
    fn name(&self) -> &'static str {
        "fiscal.InputPurchaseOpenedFromNote"
    }

    fn event_type(&self) -> &'static str {
        InputPurchaseOpenedFromNote::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: InputPurchaseOpenedFromNote = event
            .decode()
            .map_err(|_| "could not decode the InputPurchaseOpenedFromNote payload")?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                LinkPurchaseRequest {
                    invoice_id: payload.fiscal_invoice_id,
                    purchase: InvoiceOperation::InputPurchase(payload.input_purchase_id),
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            linked = response.data,
            "InputPurchaseOpenedFromNote handled"
        );
        Ok(())
    }
}
