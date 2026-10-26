use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, HarvestSurplusRecorded, InboxEntry,
};

use crate::application::usecases::ticket::repost_surplus::{
    RepostSurplusTicketsRequest, RepostSurplusTicketsUseCase,
};

pub struct HarvestSurplusRecordedSubscriber {
    usecase: RepostSurplusTicketsUseCase,
}

impl HarvestSurplusRecordedSubscriber {
    pub fn new(usecase: RepostSurplusTicketsUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for HarvestSurplusRecordedSubscriber {
    fn name(&self) -> &'static str {
        "weighing.HarvestSurplusRecorded"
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
                RepostSurplusTicketsRequest {
                    harvest_id: payload.harvest_id,
                    ticket_ids: payload.ticket_ids,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            reposted = response.data.len(),
            "HarvestSurplusRecorded handled"
        );
        Ok(())
    }
}
