use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, TicketScaleRemovalToReview,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_scale_notice::{
    ScaleNotice, SendScaleNoticeRequest, SendScaleNoticeUseCase,
};

pub struct TicketScaleRemovalToReviewSubscriber {
    usecase: SendScaleNoticeUseCase,
}

impl TicketScaleRemovalToReviewSubscriber {
    pub fn new(usecase: SendScaleNoticeUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for TicketScaleRemovalToReviewSubscriber {
    fn name(&self) -> &'static str {
        "notification.TicketScaleRemovalToReview"
    }

    fn event_type(&self) -> &'static str {
        TicketScaleRemovalToReview::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: TicketScaleRemovalToReview = event
            .decode()
            .map_err(|_| "could not decode the TicketScaleRemovalToReview payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendScaleNoticeRequest {
                    notice: ScaleNotice::RemovalToReview {
                        scale_name: payload.scale_name,
                        responsible_user_id: payload.responsible_user_id,
                        scale_code: payload.scale_code,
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
            "TicketScaleRemovalToReview handled"
        );
        Ok(())
    }
}
