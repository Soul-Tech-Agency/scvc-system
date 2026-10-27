use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, FieldApplicationStockRequested, InboxEntry,
};

use super::outcome_name;
use crate::application::usecases::movement::post_field_application_stock::{
    FieldApplicationItemInput, PostFieldApplicationStockRequest, PostFieldApplicationStockUseCase,
};

pub struct FieldApplicationStockRequestedSubscriber {
    usecase: PostFieldApplicationStockUseCase,
}

impl FieldApplicationStockRequestedSubscriber {
    pub fn new(usecase: PostFieldApplicationStockUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for FieldApplicationStockRequestedSubscriber {
    fn name(&self) -> &'static str {
        "inventory.FieldApplicationStockRequested"
    }

    fn event_type(&self) -> &'static str {
        FieldApplicationStockRequested::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: FieldApplicationStockRequested = event
            .decode()
            .map_err(|_| "could not decode the FieldApplicationStockRequested payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                PostFieldApplicationStockRequest {
                    application_id: payload.application_id,
                    harvest_id: payload.harvest_id,
                    occurred_at: payload.occurred_at,
                    items: payload
                        .items
                        .into_iter()
                        .map(|item| FieldApplicationItemInput {
                            product_id: item.product_id,
                            quantity: item.quantity,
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
            "FieldApplicationStockRequested handled"
        );
        Ok(())
    }
}
