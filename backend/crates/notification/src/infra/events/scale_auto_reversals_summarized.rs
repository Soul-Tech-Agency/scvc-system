use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, ScaleAutoReversalsSummarized,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_scale_notice::{
    ScaleNotice, SendScaleNoticeRequest, SendScaleNoticeUseCase,
};

pub struct ScaleAutoReversalsSummarizedSubscriber {
    usecase: SendScaleNoticeUseCase,
}

impl ScaleAutoReversalsSummarizedSubscriber {
    pub fn new(usecase: SendScaleNoticeUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for ScaleAutoReversalsSummarizedSubscriber {
    fn name(&self) -> &'static str {
        "notification.ScaleAutoReversalsSummarized"
    }

    fn event_type(&self) -> &'static str {
        ScaleAutoReversalsSummarized::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: ScaleAutoReversalsSummarized = event
            .decode()
            .map_err(|_| "could not decode the ScaleAutoReversalsSummarized payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendScaleNoticeRequest {
                    notice: ScaleNotice::AutoReversalsSummarized {
                        scale_name: payload.scale_name,
                        responsible_user_id: payload.responsible_user_id,
                        day: payload.day,
                        ticket_count: payload.ticket_count,
                        scale_codes: payload.scale_codes,
                    },
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .instrument(span(self.name(), event))
            .await?;

        tracing::debug!(
            event_id = %event.id,
            deliveries = response.data.len(),
            "ScaleAutoReversalsSummarized handled"
        );
        Ok(())
    }
}
