use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, PartnerPurged};

use crate::application::usecases::grain_debt::forget_reasons::{
    ForgetWaiverReasonsRequest, ForgetWaiverReasonsUseCase,
};

pub struct PartnerPurgedSubscriber {
    usecase: ForgetWaiverReasonsUseCase,
}

impl PartnerPurgedSubscriber {
    pub fn new(usecase: ForgetWaiverReasonsUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for PartnerPurgedSubscriber {
    fn name(&self) -> &'static str {
        "inventory.PartnerPurged"
    }

    fn event_type(&self) -> &'static str {
        PartnerPurged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: PartnerPurged = event
            .decode()
            .map_err(|_| "could not decode the PartnerPurged payload")?;

        let waivers = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                ForgetWaiverReasonsRequest {
                    partner_id: payload.partner_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(event_id = %event.id, waivers, "PartnerPurged handled");
        Ok(())
    }
}
