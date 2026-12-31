use chrono::{DateTime, NaiveDate, Utc};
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
    #[serde(default)]
    pub residue: Option<TicketStockResidue>,
    #[serde(default)]
    pub residue_skipped: Option<ResidueSkipped>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketStockResidue {
    pub movement_id: Uuid,
    pub product_id: Uuid,
    pub quantity_grams: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResidueSkipped {
    NoResidueProduct,
    ResidueProductUnavailable,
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
    #[serde(default)]
    pub residue_reversal_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketStockReversalRejected {
    pub ticket_id: Uuid,
    pub company_id: Uuid,
    pub code: String,
    /// With `title_has_settlements`: the bill that still has money.
    #[serde(default)]
    pub title_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceChange {
    pub company_id: Uuid,
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub delta: i64,
}

pub const ORIGIN_GRAIN_DEBT: &str = "grain_debt";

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
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default)]
    pub grain_debt_action_id: Option<Uuid>,
    #[serde(default)]
    pub price_per_sack: Option<i64>,
    #[serde(default)]
    pub due_on: Option<NaiveDate>,
    #[serde(default)]
    pub residue_of_ticket_id: Option<Uuid>,
    #[serde(default)]
    pub reverses_transfer_purpose: Option<TransferPurpose>,
    #[serde(default)]
    pub actor_user_id: Option<Uuid>,
    /// Grams of a partner's exit that his balance covered; the rest is grain he has to buy.
    /// `None` (another movement, or an event written before the field) means the whole quantity.
    #[serde(default)]
    pub covered_quantity: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurchaseRejected {
    pub purchase_id: Uuid,
    pub company_id: Uuid,
    pub code: String,
}

/// The goods of a receipt that can never enter the stock, such as a product deleted for good on the
/// way: none of them entered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputReceiptRejected {
    pub company_id: Uuid,
    pub input_purchase_id: Uuid,
    pub input_receipt_id: Uuid,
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
    InputReceiptRejected,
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

    fn movement_registered() -> MovementRegistered {
        MovementRegistered {
            movement_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            category: "grain".to_string(),
            kind: MovementKind::Transfer,
            transfer_purpose: Some(TransferPurpose::DebtWaived),
            counterparty_id: None,
            source_ticket_id: None,
            input_purchase_id: None,
            purchase_id: None,
            reverses_id: None,
            occurred_at: Utc::now(),
            changes: Vec::new(),
            origin: Some("grain_debt".to_string()),
            grain_debt_action_id: Some(Uuid::now_v7()),
            price_per_sack: Some(12_500),
            due_on: NaiveDate::from_ymd_opt(2027, 1, 15),
            residue_of_ticket_id: Some(Uuid::now_v7()),
            reverses_transfer_purpose: Some(TransferPurpose::DebtWaived),
            actor_user_id: Some(Uuid::now_v7()),
            covered_quantity: Some(24_000_000),
        }
    }

    #[test]
    fn a_movement_registered_round_trips_with_the_grain_debt_fields() {
        assert_round_trip(movement_registered());
    }

    #[test]
    fn a_movement_registered_written_before_the_grain_debt_fields_has_none_of_them() {
        let mut payload = serde_json::to_value(movement_registered()).unwrap();
        let object = payload.as_object_mut().unwrap();
        for field in [
            "origin",
            "grain_debt_action_id",
            "price_per_sack",
            "due_on",
            "residue_of_ticket_id",
            "reverses_transfer_purpose",
            "actor_user_id",
            "covered_quantity",
        ] {
            object.remove(field);
        }

        let event: MovementRegistered = serde_json::from_value(payload).unwrap();

        assert_eq!(event.origin, None);
        assert_eq!(event.grain_debt_action_id, None);
        assert_eq!(event.price_per_sack, None);
        assert_eq!(event.due_on, None);
        assert_eq!(event.residue_of_ticket_id, None);
        assert_eq!(event.reverses_transfer_purpose, None);
        assert_eq!(event.actor_user_id, None);
        assert_eq!(event.covered_quantity, None);
    }

    #[test]
    fn a_reader_that_does_not_know_the_covered_quantity_still_reads_the_event() {
        #[derive(Deserialize)]
        struct Before {
            movement_id: Uuid,
            changes: Vec<BalanceChange>,
        }
        let event = movement_registered();

        let read: Before = serde_json::from_value(serde_json::to_value(&event).unwrap()).unwrap();

        assert_eq!(read.movement_id, event.movement_id);
        assert_eq!(read.changes, event.changes);
    }

    #[test]
    fn a_ticket_stock_posted_round_trips_with_its_residue() {
        assert_round_trip(TicketStockPosted {
            ticket_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            movement_id: Uuid::now_v7(),
            negative_balance: None,
            harvest_id: None,
            residue: Some(TicketStockResidue {
                movement_id: Uuid::now_v7(),
                product_id: Uuid::now_v7(),
                quantity_grams: 420_000,
            }),
            residue_skipped: None,
        });
    }

    #[test]
    fn ticket_stock_events_written_before_the_residue_have_none() {
        let posted: TicketStockPosted = serde_json::from_value(serde_json::json!({
            "ticket_id": Uuid::now_v7(),
            "company_id": Uuid::now_v7(),
            "movement_id": Uuid::now_v7(),
        }))
        .unwrap();
        let reversed: TicketStockReversed = serde_json::from_value(serde_json::json!({
            "ticket_id": Uuid::now_v7(),
            "company_id": Uuid::now_v7(),
            "movement_id": Uuid::now_v7(),
        }))
        .unwrap();

        assert_eq!(posted.residue, None);
        assert_eq!(posted.residue_skipped, None);
        assert_eq!(reversed.residue_reversal_id, None);
    }

    #[test]
    fn residue_skipped_reasons_serialize_in_snake_case() {
        assert_eq!(
            serde_json::to_value([
                ResidueSkipped::NoResidueProduct,
                ResidueSkipped::ResidueProductUnavailable,
            ])
            .unwrap(),
            serde_json::json!(["no_residue_product", "residue_product_unavailable"])
        );
    }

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
            residue: None,
            residue_skipped: None,
            ticket_id: id(),
            company_id,
            movement_id: id(),
            negative_balance: None,
            harvest_id: None,
        });
        assert_round_trip(TicketStockPosted {
            residue: None,
            residue_skipped: None,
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
            residue_reversal_id: None,
            ticket_id: id(),
            company_id,
            movement_id: id(),
        });
        assert_round_trip(TicketStockReversalRejected {
            ticket_id: id(),
            company_id,
            code: "title_has_settlements".to_string(),
            title_id: Some(id()),
        });
        assert_round_trip(MovementRegistered {
            origin: None,
            grain_debt_action_id: None,
            price_per_sack: None,
            due_on: None,
            residue_of_ticket_id: None,
            reverses_transfer_purpose: None,
            actor_user_id: None,
            covered_quantity: None,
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
        assert_round_trip(InputReceiptRejected {
            company_id,
            input_purchase_id: id(),
            input_receipt_id: id(),
            code: "product_not_found".to_string(),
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
