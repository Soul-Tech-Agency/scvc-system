use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    AwaitingSummaryReason, Event, EventEnvelope, EventSubscriber, InboxEntry,
    TicketsAwaitingLinkSummarized,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_awaiting_link_summary::{
    SendAwaitingLinkSummaryRequest, SendAwaitingLinkSummaryUseCase,
};
use crate::enterprise::value_objects::delivery::awaiting_link::{MissingProduct, SummaryReason};

pub struct TicketsAwaitingLinkSummarizedSubscriber {
    usecase: SendAwaitingLinkSummaryUseCase,
}

impl TicketsAwaitingLinkSummarizedSubscriber {
    pub fn new(usecase: SendAwaitingLinkSummaryUseCase) -> Self {
        Self { usecase }
    }
}

fn reason(reason: AwaitingSummaryReason) -> SummaryReason {
    match reason {
        AwaitingSummaryReason::CatchUp => SummaryReason::CatchUp,
        AwaitingSummaryReason::Night => SummaryReason::Night,
        AwaitingSummaryReason::Ceiling => SummaryReason::Ceiling,
    }
}

#[async_trait]
impl EventSubscriber for TicketsAwaitingLinkSummarizedSubscriber {
    fn name(&self) -> &'static str {
        "notification.TicketsAwaitingLinkSummarized"
    }

    fn event_type(&self) -> &'static str {
        TicketsAwaitingLinkSummarized::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: TicketsAwaitingLinkSummarized = event
            .decode()
            .map_err(|_| "could not decode the TicketsAwaitingLinkSummarized payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendAwaitingLinkSummaryRequest {
                    scale_id: payload.scale_id,
                    scale_name: payload.scale_name,
                    responsible_user_id: payload.responsible_user_id,
                    reason: reason(payload.reason),
                    ticket_count: payload.ticket_count,
                    from: payload.from,
                    to: payload.to,
                    product_codes: payload
                        .product_codes
                        .into_iter()
                        .map(|product| MissingProduct {
                            code: product.code,
                            name: product.name,
                        })
                        .collect(),
                    product_code_count: payload.product_code_count,
                    producer_code_count: payload.producer_code_count,
                    ceiling_window_start: payload.ceiling_window_start,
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
            "TicketsAwaitingLinkSummarized handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::Caller;
    use shared_kernel::events::MissingProduct as EventMissingProduct;
    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{ana, member};

    #[tokio::test]
    async fn tells_the_responsible_of_the_scale_in_the_event() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber =
            TicketsAwaitingLinkSummarizedSubscriber::new(SendAwaitingLinkSummaryUseCase::new(
                repository.clone(),
                Arc::new(
                    FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]),
                ),
                gateway.clone(),
                "Safra".to_string(),
                "https://app.example.com".to_string(),
            ));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &TicketsAwaitingLinkSummarized {
                company_id,
                scale_id: Uuid::now_v7(),
                scale_name: "Entrada".to_string(),
                responsible_user_id: ana.user_id,
                reason: AwaitingSummaryReason::Night,
                ticket_count: 5,
                from: "2026-10-30T01:00:00Z".parse().unwrap(),
                to: "2026-10-30T08:00:00Z".parse().unwrap(),
                product_codes: vec![EventMissingProduct {
                    code: "SOJA01".to_string(),
                    name: Some("Soja".to_string()),
                }],
                product_code_count: 1,
                producer_code_count: 2,
                ceiling_window_start: None,
            },
        );

        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert!(sent[0].body.contains("5 tickets chegaram entre 22h e 6h"));
        assert!(sent[0].body.contains("2 códigos de produtor"));
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.TicketsAwaitingLinkSummarized",
        }));
    }
}
