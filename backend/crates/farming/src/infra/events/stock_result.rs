use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, FieldApplicationReversalRejected,
    FieldApplicationStockPosted, FieldApplicationStockRejected, FieldApplicationStockReversed,
    InboxEntry,
};
use uuid::Uuid;

use crate::application::usecases::application::apply_stock_result::{
    Applied, ApplyApplicationStockResultRequest, ApplyApplicationStockResultUseCase, StockResult,
};
use crate::enterprise::entities::application::PostedItem;

type Decoded = (Uuid, Uuid, StockResult);
type Decode = fn(&EventEnvelope) -> Result<Decoded, &'static str>;

pub struct StockResultSubscriber {
    usecase: Arc<ApplyApplicationStockResultUseCase>,
    name: &'static str,
    event_type: &'static str,
    decode: Decode,
}

fn posted(event: &EventEnvelope) -> Result<Decoded, &'static str> {
    let payload: FieldApplicationStockPosted = event
        .decode()
        .map_err(|_| "could not decode the FieldApplicationStockPosted payload")?;
    Ok((
        payload.company_id,
        payload.application_id,
        StockResult::Posted(
            payload
                .items
                .into_iter()
                .map(|item| PostedItem {
                    product_id: item.product_id,
                    movement_id: item.movement_id,
                    cost: item.cost,
                })
                .collect(),
        ),
    ))
}

fn rejected(event: &EventEnvelope) -> Result<Decoded, &'static str> {
    let payload: FieldApplicationStockRejected = event
        .decode()
        .map_err(|_| "could not decode the FieldApplicationStockRejected payload")?;
    Ok((
        payload.company_id,
        payload.application_id,
        StockResult::Rejected {
            code: payload.code,
            product_id: payload.product_id,
        },
    ))
}

fn reversed(event: &EventEnvelope) -> Result<Decoded, &'static str> {
    let payload: FieldApplicationStockReversed = event
        .decode()
        .map_err(|_| "could not decode the FieldApplicationStockReversed payload")?;
    Ok((
        payload.company_id,
        payload.application_id,
        StockResult::Reversed,
    ))
}

fn reversal_rejected(event: &EventEnvelope) -> Result<Decoded, &'static str> {
    let payload: FieldApplicationReversalRejected = event
        .decode()
        .map_err(|_| "could not decode the FieldApplicationReversalRejected payload")?;
    Ok((
        payload.company_id,
        payload.application_id,
        StockResult::ReversalRejected { code: payload.code },
    ))
}

impl StockResultSubscriber {
    pub fn all(usecase: ApplyApplicationStockResultUseCase) -> Vec<Self> {
        let usecase = Arc::new(usecase);
        let subscriber = |name, event_type, decode| Self {
            usecase: usecase.clone(),
            name,
            event_type,
            decode,
        };
        vec![
            subscriber(
                "farming.FieldApplicationStockPosted",
                FieldApplicationStockPosted::TYPE,
                posted as Decode,
            ),
            subscriber(
                "farming.FieldApplicationStockRejected",
                FieldApplicationStockRejected::TYPE,
                rejected,
            ),
            subscriber(
                "farming.FieldApplicationStockReversed",
                FieldApplicationStockReversed::TYPE,
                reversed,
            ),
            subscriber(
                "farming.FieldApplicationReversalRejected",
                FieldApplicationReversalRejected::TYPE,
                reversal_rejected,
            ),
        ]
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

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let (company_id, application_id, result) = (self.decode)(event)?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, company_id),
                ApplyApplicationStockResultRequest {
                    application_id,
                    result,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name,
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            outcome = match response.data {
                Applied::Changed => "changed",
                Applied::Ignored => "ignored",
                Applied::Duplicate => "duplicate",
            },
            "{} handled",
            self.event_type
        );
        Ok(())
    }
}
