use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, FieldApplicationReversalRequested, InboxEntry,
};

use super::outcome_name;
use crate::application::usecases::movement::reverse_field_application_stock::{
    ReverseFieldApplicationStockRequest, ReverseFieldApplicationStockUseCase,
};

pub struct FieldApplicationReversalRequestedSubscriber {
    usecase: ReverseFieldApplicationStockUseCase,
}

impl FieldApplicationReversalRequestedSubscriber {
    pub fn new(usecase: ReverseFieldApplicationStockUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for FieldApplicationReversalRequestedSubscriber {
    fn name(&self) -> &'static str {
        "inventory.FieldApplicationReversalRequested"
    }

    fn event_type(&self) -> &'static str {
        FieldApplicationReversalRequested::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: FieldApplicationReversalRequested = event
            .decode()
            .map_err(|_| "could not decode the FieldApplicationReversalRequested payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                ReverseFieldApplicationStockRequest {
                    application_id: payload.application_id,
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
            "FieldApplicationReversalRequested handled"
        );
        Ok(())
    }
}
