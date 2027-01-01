use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, PurchaseRegistered,
};

use crate::application::usecases::invoice::link_purchase::{
    LinkPurchaseRequest, LinkPurchaseUseCase,
};
use crate::enterprise::value_objects::invoice::InvoiceOperation;

pub struct PurchaseRegisteredSubscriber {
    usecase: LinkPurchaseUseCase,
}

impl PurchaseRegisteredSubscriber {
    pub fn new(usecase: LinkPurchaseUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for PurchaseRegisteredSubscriber {
    fn name(&self) -> &'static str {
        "fiscal.PurchaseRegistered"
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
        let Some(invoice_id) = payload.fiscal_invoice_id else {
            return Ok(());
        };

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                LinkPurchaseRequest {
                    invoice_id,
                    purchase: InvoiceOperation::Purchase(payload.purchase_id),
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
            "PurchaseRegistered handled"
        );
        Ok(())
    }
}
