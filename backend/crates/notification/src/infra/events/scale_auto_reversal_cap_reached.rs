use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, ScaleAutoReversalCapReached,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_scale_notice::{
    ScaleNotice, SendScaleNoticeRequest, SendScaleNoticeUseCase,
};

pub struct ScaleAutoReversalCapReachedSubscriber {
    usecase: SendScaleNoticeUseCase,
}

impl ScaleAutoReversalCapReachedSubscriber {
    pub fn new(usecase: SendScaleNoticeUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for ScaleAutoReversalCapReachedSubscriber {
    fn name(&self) -> &'static str {
        "notification.ScaleAutoReversalCapReached"
    }

    fn event_type(&self) -> &'static str {
        ScaleAutoReversalCapReached::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: ScaleAutoReversalCapReached = event
            .decode()
            .map_err(|_| "could not decode the ScaleAutoReversalCapReached payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendScaleNoticeRequest {
                    notice: ScaleNotice::AutoReversalCapReached {
                        scale_name: payload.scale_name,
                        daily_cap: payload.daily_cap,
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
            "ScaleAutoReversalCapReached handled"
        );
        Ok(())
    }
}
