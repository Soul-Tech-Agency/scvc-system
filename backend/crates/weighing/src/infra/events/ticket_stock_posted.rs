use async_trait::async_trait;
use serde::{Deserialize, Deserializer};
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, TicketStockPosted};
use uuid::Uuid;

use crate::application::usecases::ticket::apply_stock_result::{
    ApplyStockResultRequest, ApplyStockResultUseCase, StockResult,
};
use crate::enterprise::value_objects::negative_balance::NegativeBalance;
use crate::enterprise::value_objects::residue::{ResidueAnswer, TicketResidue};

/// The balance the posting left below zero, as `inventory` reported it. A
/// quantity that is not below zero breaks `inventory`'s contract; the ticket
/// is posted without the fact rather than left waiting.
fn negative_balance(payload: &TicketStockPosted) -> Option<NegativeBalance> {
    let reported = payload.negative_balance?;
    match NegativeBalance::new(reported.harvest_id, reported.quantity) {
        Ok(balance) => Some(balance),
        Err(_) => {
            tracing::warn!(
                ticket_id = %payload.ticket_id,
                "TicketStockPosted carried a negative balance that is not below zero"
            );
            None
        }
    }
}

/// What `inventory` did with the impurity of the load. A residue that is not above zero breaks its
/// contract; the ticket is posted without it rather than left waiting.
fn residue(payload: &TicketStockPosted) -> Option<ResidueAnswer> {
    let Some(reported) = payload.residue else {
        return payload.residue_skipped.map(ResidueAnswer::Skipped);
    };
    match TicketResidue::new(
        reported.movement_id,
        reported.product_id,
        reported.quantity_grams,
    ) {
        Ok(residue) => Some(ResidueAnswer::Recorded(residue)),
        Err(_) => {
            tracing::warn!(
                ticket_id = %payload.ticket_id,
                "TicketStockPosted carried a residue that is not above zero"
            );
            None
        }
    }
}

#[derive(Deserialize)]
struct PostedHarvest {
    #[serde(default, deserialize_with = "present")]
    harvest_id: Option<Option<Uuid>>,
}

fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Option<Uuid>>, D::Error> {
    Option::<Uuid>::deserialize(deserializer).map(Some)
}

/// The harvest the posting landed on, once `inventory` reports it
/// (`harvest_id`, ADR 0008 §R2); `None` for an event without the field.
fn posted_harvest(event: &EventEnvelope) -> Option<Option<Uuid>> {
    PostedHarvest::deserialize(&event.payload)
        .ok()
        .and_then(|posted| posted.harvest_id)
}

pub struct TicketStockPostedSubscriber {
    usecase: ApplyStockResultUseCase,
}

impl TicketStockPostedSubscriber {
    pub fn new(usecase: ApplyStockResultUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for TicketStockPostedSubscriber {
    fn name(&self) -> &'static str {
        "weighing.TicketStockPosted"
    }

    fn event_type(&self) -> &'static str {
        TicketStockPosted::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: TicketStockPosted = event
            .decode()
            .map_err(|_| "could not decode the TicketStockPosted payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                ApplyStockResultRequest {
                    ticket_id: payload.ticket_id,
                    result: match posted_harvest(event) {
                        Some(harvest) => StockResult::PostedIn {
                            movement_id: payload.movement_id,
                            negative_balance: negative_balance(&payload),
                            harvest: Some(harvest),
                            residue: residue(&payload),
                        },
                        None => StockResult::Posted {
                            movement_id: payload.movement_id,
                            negative_balance: negative_balance(&payload),
                        },
                    },
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            applied = response.data.is_some(),
            "TicketStockPosted handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::Caller;

    use super::*;

    fn event(payload: serde_json::Value) -> EventEnvelope {
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &TicketStockPosted {
                residue: None,
                residue_skipped: None,
                ticket_id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
                movement_id: Uuid::now_v7(),
                negative_balance: None,
                harvest_id: None,
            },
        );
        if let (Some(target), Some(extra)) = (event.payload.as_object_mut(), payload.as_object()) {
            target.remove("harvest_id");
            target.extend(extra.clone());
        }
        event
    }

    #[test]
    fn the_posted_harvest_is_read_only_when_inventory_reports_it() {
        let harvest = Uuid::now_v7();

        assert_eq!(
            posted_harvest(&event(json!({ "harvest_id": harvest }))),
            Some(Some(harvest))
        );
        assert_eq!(
            posted_harvest(&event(json!({ "harvest_id": null }))),
            Some(None)
        );
        assert_eq!(posted_harvest(&event(json!({}))), None);
    }
}
