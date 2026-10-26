use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, HarvestSurplusRejected, InboxEntry,
};

use crate::application::usecases::harvest_closing::apply_surplus_result::{
    ApplyHarvestSurplusResultRequest, ApplyHarvestSurplusResultUseCase, SurplusResult,
};

pub struct HarvestSurplusRejectedSubscriber {
    usecase: ApplyHarvestSurplusResultUseCase,
}

impl HarvestSurplusRejectedSubscriber {
    pub fn new(usecase: ApplyHarvestSurplusResultUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for HarvestSurplusRejectedSubscriber {
    fn name(&self) -> &'static str {
        "finance.HarvestSurplusRejected"
    }

    fn event_type(&self) -> &'static str {
        HarvestSurplusRejected::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: HarvestSurplusRejected = event
            .decode()
            .map_err(|_| "could not decode the HarvestSurplusRejected payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                ApplyHarvestSurplusResultRequest {
                    closing_id: payload.closing_id,
                    result: SurplusResult::Rejected(payload.code),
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
            "HarvestSurplusRejected handled"
        );
        Ok(())
    }
}
