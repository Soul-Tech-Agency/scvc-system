use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::value_objects::{MovementKind, TransferPurpose};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductPurged {
    pub product_id: Uuid,
    pub company_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketStockPosted {
    pub ticket_id: Uuid,
    pub company_id: Uuid,
    pub movement_id: Uuid,
    /// The producer's balance after the posting, when the posting left it
    /// below zero (ADR 0013). Absent in events written before the rule.
    #[serde(default)]
    pub negative_balance: Option<TicketNegativeBalance>,
    #[serde(default)]
    pub harvest_id: Option<Uuid>,
}

/// The balance an outbound ticket left below zero: the harvest it landed on
/// and the quantity after the posting, in grams (always negative).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketNegativeBalance {
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketStockRejected {
    pub ticket_id: Uuid,
    pub company_id: Uuid,
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketStockReversed {
    pub ticket_id: Uuid,
    pub company_id: Uuid,
    pub movement_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketStockReversalRejected {
    pub ticket_id: Uuid,
    pub company_id: Uuid,
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceChange {
    pub company_id: Uuid,
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub delta: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovementRegistered {
    pub movement_id: Uuid,
    pub company_id: Uuid,
    pub product_id: Uuid,
    pub category: String,
    pub kind: MovementKind,
    pub transfer_purpose: Option<TransferPurpose>,
    pub counterparty_id: Option<Uuid>,
    pub source_ticket_id: Option<Uuid>,
    pub input_purchase_id: Option<Uuid>,
    pub purchase_id: Option<Uuid>,
    pub reverses_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
    pub changes: Vec<BalanceChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurchaseRejected {
    pub purchase_id: Uuid,
    pub company_id: Uuid,
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarvestSurplusMovement {
    pub product_id: Uuid,
    pub movement_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarvestSurplusRecorded {
    pub closing_id: Uuid,
    pub company_id: Uuid,
    pub harvest_id: Uuid,
    pub movements: Vec<HarvestSurplusMovement>,
    pub ticket_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarvestSurplusRejected {
    pub closing_id: Uuid,
    pub company_id: Uuid,
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldApplicationItemCost {
    pub product_id: Uuid,
    pub movement_id: Uuid,
    pub cost: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldApplicationStockPosted {
    pub application_id: Uuid,
    pub company_id: Uuid,
    pub items: Vec<FieldApplicationItemCost>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldApplicationStockRejected {
    pub application_id: Uuid,
    pub company_id: Uuid,
    pub code: String,
    pub product_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldApplicationStockReversed {
    pub application_id: Uuid,
    pub company_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldApplicationReversalRejected {
    pub application_id: Uuid,
    pub company_id: Uuid,
    pub code: String,
}

impl_event!(
    ProductPurged,
    TicketStockPosted,
    TicketStockRejected,
    TicketStockReversed,
    TicketStockReversalRejected,
    MovementRegistered,
    PurchaseRejected,
    HarvestSurplusRecorded,
    HarvestSurplusRejected,
    FieldApplicationStockPosted,
    FieldApplicationStockRejected,
    FieldApplicationStockReversed,
    FieldApplicationReversalRejected,
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::assert_round_trip;

    #[test]
    fn a_ticket_stock_posted_written_before_the_negative_balance_still_parses() {
        let ticket_id = Uuid::now_v7();
        let payload = serde_json::json!({
            "ticket_id": ticket_id,
            "company_id": Uuid::now_v7(),
            "movement_id": Uuid::now_v7(),
        });

        let event: TicketStockPosted = serde_json::from_value(payload).unwrap();

        assert_eq!(event.ticket_id, ticket_id);
        assert_eq!(event.negative_balance, None);
    }

    #[test]
    fn a_ticket_stock_posted_written_before_the_harvest_pin_has_no_harvest() {
        let payload = serde_json::json!({
            "ticket_id": Uuid::now_v7(),
            "company_id": Uuid::now_v7(),
            "movement_id": Uuid::now_v7(),
            "negative_balance": null,
        });

        let event: TicketStockPosted = serde_json::from_value(payload).unwrap();

        assert_eq!(event.harvest_id, None);
    }

    #[test]
    fn every_inventory_event_round_trips_through_an_envelope() {
        let id = Uuid::now_v7;
        let company_id = id();

        assert_round_trip(ProductPurged {
            product_id: id(),
            company_id,
        });
        assert_round_trip(TicketStockPosted {
            ticket_id: id(),
            company_id,
            movement_id: id(),
            negative_balance: None,
            harvest_id: None,
        });
        assert_round_trip(TicketStockPosted {
            ticket_id: id(),
            company_id,
            movement_id: id(),
            negative_balance: Some(TicketNegativeBalance {
                harvest_id: Some(id()),
                quantity: -1_500,
            }),
            harvest_id: Some(id()),
        });
        assert_round_trip(TicketStockRejected {
            ticket_id: id(),
            company_id,
            code: "insufficient_stock".to_string(),
        });
        assert_round_trip(TicketStockReversed {
            ticket_id: id(),
            company_id,
            movement_id: id(),
        });
        assert_round_trip(TicketStockReversalRejected {
            ticket_id: id(),
            company_id,
            code: "insufficient_stock".to_string(),
        });
        assert_round_trip(MovementRegistered {
            movement_id: id(),
            company_id,
            product_id: id(),
            category: "grain".to_string(),
            kind: MovementKind::Transfer,
            transfer_purpose: Some(TransferPurpose::Purchase),
            counterparty_id: None,
            source_ticket_id: None,
            input_purchase_id: None,
            purchase_id: Some(id()),
            reverses_id: None,
            occurred_at: Utc::now(),
            changes: vec![
                BalanceChange {
                    company_id,
                    product_id: id(),
                    owner_id: Some(id()),
                    harvest_id: Some(id()),
                    delta: -1_000,
                },
                BalanceChange {
                    company_id,
                    product_id: id(),
                    owner_id: None,
                    harvest_id: Some(id()),
                    delta: 1_000,
                },
            ],
        });
        assert_round_trip(PurchaseRejected {
            purchase_id: id(),
            company_id,
            code: "insufficient_stock".to_string(),
        });
        assert_round_trip(HarvestSurplusRecorded {
            closing_id: id(),
            company_id,
            harvest_id: id(),
            movements: vec![HarvestSurplusMovement {
                product_id: id(),
                movement_id: id(),
            }],
            ticket_ids: vec![id()],
        });
        assert_round_trip(HarvestSurplusRejected {
            closing_id: id(),
            company_id,
            code: "product_not_found".to_string(),
        });
        assert_round_trip(FieldApplicationStockPosted {
            application_id: id(),
            company_id,
            items: vec![FieldApplicationItemCost {
                product_id: id(),
                movement_id: id(),
                cost: 50_000,
            }],
        });
        assert_round_trip(FieldApplicationStockRejected {
            application_id: id(),
            company_id,
            code: "insufficient_stock".to_string(),
            product_id: Some(id()),
        });
        assert_round_trip(FieldApplicationStockReversed {
            application_id: id(),
            company_id,
        });
        assert_round_trip(FieldApplicationReversalRejected {
            application_id: id(),
            company_id,
            code: "movement_not_found".to_string(),
        });
    }
}
