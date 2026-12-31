use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, PartnerPurged};

use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;

pub struct PartnerPurgedSubscriber {
    usecase: ForgetEncontroReasonsUseCase,
}

impl PartnerPurgedSubscriber {
    pub fn new(usecase: ForgetEncontroReasonsUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for PartnerPurgedSubscriber {
    fn name(&self) -> &'static str {
        "finance.PartnerPurged"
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
        self.usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                payload.partner_id,
                InboxEntry {
                    event_id: event.id,
                    subscriber: self.name(),
                },
            )
            .await?;
        Ok(())
    }
}
