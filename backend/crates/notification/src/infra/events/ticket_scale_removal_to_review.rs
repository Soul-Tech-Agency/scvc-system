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
                    notice: ScaleNotice::ToReview {
                        kind: payload.kind,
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::Caller;
    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

    use shared_kernel::events::ScaleReviewKind;

    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{ana, bruno, member, owner};

    #[tokio::test]
    async fn sends_the_notice_once_and_records_the_inbox_entry() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = TicketScaleRemovalToReviewSubscriber::new(SendScaleNoticeUseCase::new(
            repository.clone(),
            Arc::new(
                FakeRecipientDirectory::default()
                    .with_members(company_id, vec![member(&ana), owner(&bruno)]),
            ),
            gateway.clone(),
            "Safra".to_string(),
        ));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &TicketScaleRemovalToReview {
                company_id,
                scale_id: Uuid::now_v7(),
                scale_name: "Entrada".to_string(),
                responsible_user_id: ana.user_id,
                ticket_id: Uuid::now_v7(),
                scale_code: "1148".to_string(),
                kind: ScaleReviewKind::Removal,
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(sent[0].destination, "+5514999999999");
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.TicketScaleRemovalToReview",
        }));
    }

    #[tokio::test]
    async fn a_change_sent_to_review_is_told_as_changed_at_the_scale() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = TicketScaleRemovalToReviewSubscriber::new(SendScaleNoticeUseCase::new(
            Arc::new(FakeDeliveryRepository::default()),
            Arc::new(
                FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]),
            ),
            gateway.clone(),
            "Safra".to_string(),
        ));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &TicketScaleRemovalToReview {
                company_id,
                scale_id: Uuid::now_v7(),
                scale_name: "Entrada".to_string(),
                responsible_user_id: ana.user_id,
                ticket_id: Uuid::now_v7(),
                scale_code: "1148".to_string(),
                kind: ScaleReviewKind::Change,
            },
        );

        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(
            sent[0].body,
            "O ticket 1148 da balança Entrada foi alterado na balança e precisa de revisão em Balança: para revisar."
        );
    }

    #[tokio::test]
    async fn fails_on_a_payload_it_cannot_decode() {
        let subscriber = TicketScaleRemovalToReviewSubscriber::new(SendScaleNoticeUseCase::new(
            Arc::new(FakeDeliveryRepository::default()),
            Arc::new(FakeRecipientDirectory::default()),
            Arc::new(FakeMessageGateway::default()),
            "Safra".to_string(),
        ));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &TicketScaleRemovalToReview {
                company_id: Uuid::now_v7(),
                scale_id: Uuid::now_v7(),
                scale_name: "Entrada".to_string(),
                responsible_user_id: Uuid::now_v7(),
                ticket_id: Uuid::now_v7(),
                scale_code: "1148".to_string(),
                kind: ScaleReviewKind::Removal,
            },
        );
        event.payload = serde_json::json!({ "unexpected": true });

        assert!(subscriber.handle(&event).await.is_err());
    }
}
