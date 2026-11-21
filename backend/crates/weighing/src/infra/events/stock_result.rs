use std::error::Error;
use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, TicketStockPosted, TicketStockRejected,
    TicketStockReversalRejected, TicketStockReversed,
};
use uuid::Uuid;

use super::decode;
use crate::application::usecases::stock::apply::{
    ApplyStockResultRequest, ApplyStockResultUseCase,
};
use crate::enterprise::entities::StockResult;

type Decoder =
    fn(&EventEnvelope) -> Result<(Uuid, Uuid, StockResult), Box<dyn Error + Send + Sync>>;

pub(crate) struct StockResultSubscriber {
    name: &'static str,
    event_type: &'static str,
    decoder: Decoder,
    usecase: Arc<ApplyStockResultUseCase>,
}

impl StockResultSubscriber {
    pub(crate) fn posted(usecase: Arc<ApplyStockResultUseCase>) -> Self {
        Self {
            name: "weighing.TicketStockPosted",
            event_type: TicketStockPosted::TYPE,
            decoder: |event| {
                let p = decode::<TicketStockPosted>(event)?;
                Ok((
                    p.company_id,
                    p.ticket_id,
                    StockResult::Posted(p.movement_id),
                ))
            },
            usecase,
        }
    }

    pub(crate) fn rejected(usecase: Arc<ApplyStockResultUseCase>) -> Self {
        Self {
            name: "weighing.TicketStockRejected",
            event_type: TicketStockRejected::TYPE,
            decoder: |event| {
                let p = decode::<TicketStockRejected>(event)?;
                Ok((p.company_id, p.ticket_id, StockResult::Rejected(p.code)))
            },
            usecase,
        }
    }

    pub(crate) fn reversed(usecase: Arc<ApplyStockResultUseCase>) -> Self {
        Self {
            name: "weighing.TicketStockReversed",
            event_type: TicketStockReversed::TYPE,
            decoder: |event| {
                let p = decode::<TicketStockReversed>(event)?;
                Ok((
                    p.company_id,
                    p.ticket_id,
                    StockResult::Reversed(p.movement_id),
                ))
            },
            usecase,
        }
    }

    pub(crate) fn reversal_rejected(usecase: Arc<ApplyStockResultUseCase>) -> Self {
        Self {
            name: "weighing.TicketStockReversalRejected",
            event_type: TicketStockReversalRejected::TYPE,
            decoder: |event| {
                let p = decode::<TicketStockReversalRejected>(event)?;
                Ok((
                    p.company_id,
                    p.ticket_id,
                    StockResult::ReversalRejected(p.code),
                ))
            },
            usecase,
        }
    }
}

#[async_trait]
impl EventSubscriber for StockResultSubscriber {
    fn name(&self) -> &'static str {
        self.name
    }

    fn event_type(&self) -> &'static str {
        self.event_type
    }

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let (company_id, ticket_id, result) = (self.decoder)(event)?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, company_id),
                ApplyStockResultRequest {
                    ticket_id,
                    result,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name,
                    },
                },
            )
            .await?;
        tracing::debug!(%ticket_id, applied = response.applied, "ticket stock result");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;

    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::enterprise::entities::ticket::tests::{fields, links, ticket};
    use crate::enterprise::value_objects::StockStatus;

    #[tokio::test]
    async fn each_answer_has_its_name_and_moves_the_waiting_ticket() {
        let fake = FakeWeighing::new();
        let usecase = Arc::new(ApplyStockResultUseCase::new(fake.clone()));
        let company_id = Uuid::now_v7();
        let mut requested = ticket(fields(company_id, Uuid::now_v7()));
        requested.enter_stock(&links(Some(Uuid::now_v7()), Some(Uuid::now_v7())));
        fake.add_ticket(requested.clone());
        let subscribers = [
            StockResultSubscriber::posted(usecase.clone()),
            StockResultSubscriber::rejected(usecase.clone()),
            StockResultSubscriber::reversed(usecase.clone()),
            StockResultSubscriber::reversal_rejected(usecase.clone()),
        ];
        let movement_id = Uuid::now_v7();

        subscribers[0]
            .handle(&EventEnvelope::new(
                &Caller::system(None),
                &TicketStockPosted {
                    ticket_id: requested.id(),
                    company_id,
                    movement_id,
                },
            ))
            .await
            .unwrap();

        let names: Vec<_> = subscribers
            .iter()
            .map(|s| (s.name(), s.event_type()))
            .collect();
        assert_eq!(
            names,
            [
                ("weighing.TicketStockPosted", "TicketStockPosted"),
                ("weighing.TicketStockRejected", "TicketStockRejected"),
                ("weighing.TicketStockReversed", "TicketStockReversed"),
                (
                    "weighing.TicketStockReversalRejected",
                    "TicketStockReversalRejected"
                ),
            ]
        );
        let stored = fake.ticket(requested.id()).unwrap();
        assert_eq!(stored.stock().status, StockStatus::Posted);
        assert_eq!(stored.stock().movement_id, Some(movement_id));
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload_without_echoing_it() {
        let subscriber = StockResultSubscriber::rejected(Arc::new(ApplyStockResultUseCase::new(
            FakeWeighing::new(),
        )));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &TicketStockRejected {
                ticket_id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
                code: "insufficient_stock".into(),
            },
        );
        event.payload = serde_json::json!({ "secret": "x" });

        let error = subscriber.handle(&event).await.unwrap_err();

        assert_eq!(error.to_string(), "invalid TicketStockRejected payload");
    }
}
