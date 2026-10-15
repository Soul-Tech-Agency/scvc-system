use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, PurchaseRejected};

use crate::application::usecases::purchase::reject::{
    RejectPurchaseRequest, RejectPurchaseUseCase,
};

pub struct PurchaseRejectedSubscriber {
    usecase: RejectPurchaseUseCase,
}

impl PurchaseRejectedSubscriber {
    pub fn new(usecase: RejectPurchaseUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for PurchaseRejectedSubscriber {
    fn name(&self) -> &'static str {
        "finance.PurchaseRejected"
    }

    fn event_type(&self) -> &'static str {
        PurchaseRejected::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: PurchaseRejected = event
            .decode()
            .map_err(|_| "could not decode the PurchaseRejected payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RejectPurchaseRequest {
                    purchase_id: payload.purchase_id,
                    code: payload.code,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            canceled = response.data.is_some(),
            "PurchaseRejected handled"
        );
        Ok(())
    }
}
