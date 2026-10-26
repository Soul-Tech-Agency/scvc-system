use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, HarvestClosed, InboxEntry};

use super::outcome_name;
use crate::application::usecases::movement::register_harvest_surplus::{
    HarvestSurplusInput, RegisterHarvestSurplusRequest, RegisterHarvestSurplusUseCase,
};

pub struct HarvestClosedSubscriber {
    usecase: RegisterHarvestSurplusUseCase,
}

impl HarvestClosedSubscriber {
    pub fn new(usecase: RegisterHarvestSurplusUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for HarvestClosedSubscriber {
    fn name(&self) -> &'static str {
        "inventory.HarvestClosed"
    }

    fn event_type(&self) -> &'static str {
        HarvestClosed::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: HarvestClosed = event
            .decode()
            .map_err(|_| "could not decode the HarvestClosed payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RegisterHarvestSurplusRequest {
                    closing_id: payload.closing_id,
                    harvest_id: payload.harvest_id,
                    occurred_at: payload.occurred_at,
                    surplus: payload
                        .surplus
                        .into_iter()
                        .map(|item| HarvestSurplusInput {
                            product_id: item.product_id,
                            quantity: item.quantity,
                            ticket_ids: item.ticket_ids,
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
            "HarvestClosed handled"
        );
        Ok(())
    }
}
