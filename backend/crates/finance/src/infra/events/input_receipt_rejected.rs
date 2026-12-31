use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, InputReceiptRejected,
};

use crate::application::usecases::input_purchase::reject_receipt::{
    RejectInputReceiptRequest, RejectInputReceiptUseCase,
};

pub struct InputReceiptRejectedSubscriber {
    usecase: RejectInputReceiptUseCase,
}

impl InputReceiptRejectedSubscriber {
    pub fn new(usecase: RejectInputReceiptUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for InputReceiptRejectedSubscriber {
    fn name(&self) -> &'static str {
        "finance.InputReceiptRejected"
    }

    fn event_type(&self) -> &'static str {
        InputReceiptRejected::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: InputReceiptRejected = event
            .decode()
            .map_err(|_| "could not decode the InputReceiptRejected payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RejectInputReceiptRequest {
                    input_purchase_id: payload.input_purchase_id,
                    input_receipt_id: payload.input_receipt_id,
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
            undone = response.data.is_some(),
            "InputReceiptRejected handled"
        );
        Ok(())
    }
}
