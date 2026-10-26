use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, HarvestSurplusRecorded, InboxEntry,
};

use crate::application::usecases::harvest_closing::apply_surplus_result::{
    ApplyHarvestSurplusResultRequest, ApplyHarvestSurplusResultUseCase, SurplusResult,
};

pub struct HarvestSurplusRecordedSubscriber {
    usecase: ApplyHarvestSurplusResultUseCase,
}

impl HarvestSurplusRecordedSubscriber {
    pub fn new(usecase: ApplyHarvestSurplusResultUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for HarvestSurplusRecordedSubscriber {
    fn name(&self) -> &'static str {
        "finance.HarvestSurplusRecorded"
    }

    fn event_type(&self) -> &'static str {
        HarvestSurplusRecorded::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: HarvestSurplusRecorded = event
            .decode()
            .map_err(|_| "could not decode the HarvestSurplusRecorded payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                ApplyHarvestSurplusResultRequest {
                    closing_id: payload.closing_id,
                    result: SurplusResult::Recorded(
                        payload
                            .movements
                            .iter()
                            .map(|movement| (movement.product_id, movement.movement_id))
                            .collect(),
                    ),
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            applied = response.applied,
            "HarvestSurplusRecorded handled"
        );
        Ok(())
    }
}
