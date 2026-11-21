use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Event;
use crate::value_objects::TicketStockKind;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketStockRequested {
    pub ticket_id: Uuid,
    pub company_id: Uuid,
    pub kind: TicketStockKind,
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub counterparty_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub quantity_grams: i64,
    pub occurred_at: DateTime<Utc>,
}

impl Event for TicketStockRequested {
    const TYPE: &'static str = "TicketStockRequested";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketStockReversalRequested {
    pub ticket_id: Uuid,
    pub company_id: Uuid,
    pub movement_id: Uuid,
}

impl Event for TicketStockReversalRequested {
    const TYPE: &'static str = "TicketStockReversalRequested";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketsAwaitingStockDetected {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub ticket_count: i64,
}

impl Event for TicketsAwaitingStockDetected {
    const TYPE: &'static str = "TicketsAwaitingStockDetected";
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use serde_json::{Value, json};

    use super::*;

    fn id(value: u128) -> Uuid {
        Uuid::from_u128(value)
    }

    fn frozen<E: Event + std::fmt::Debug + PartialEq + Clone>(
        event: E,
        expected: Value,
        name: &str,
    ) {
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_value::<E>(json).ok(), Some(event));
        assert_eq!(E::TYPE, name);
        assert!(!E::SENSITIVE);
    }

    #[test]
    fn ticket_stock_requested_is_frozen() {
        frozen(
            TicketStockRequested {
                ticket_id: id(1),
                company_id: id(2),
                kind: TicketStockKind::Exit,
                product_id: id(3),
                owner_id: Some(id(4)),
                counterparty_id: None,
                harvest_id: Some(id(5)),
                quantity_grams: 33_000_000,
                occurred_at: Utc.with_ymd_and_hms(2026, 10, 13, 18, 5, 0).unwrap(),
            },
            json!({
                "ticket_id": "00000000-0000-0000-0000-000000000001",
                "company_id": "00000000-0000-0000-0000-000000000002",
                "kind": "exit",
                "product_id": "00000000-0000-0000-0000-000000000003",
                "owner_id": "00000000-0000-0000-0000-000000000004",
                "counterparty_id": null,
                "harvest_id": "00000000-0000-0000-0000-000000000005",
                "quantity_grams": 33_000_000,
                "occurred_at": "2026-10-13T18:05:00Z"
            }),
            "TicketStockRequested",
        );
    }

    #[test]
    fn ticket_stock_reversal_requested_is_frozen() {
        frozen(
            TicketStockReversalRequested {
                ticket_id: id(1),
                company_id: id(2),
                movement_id: id(3),
            },
            json!({
                "ticket_id": "00000000-0000-0000-0000-000000000001",
                "company_id": "00000000-0000-0000-0000-000000000002",
                "movement_id": "00000000-0000-0000-0000-000000000003"
            }),
            "TicketStockReversalRequested",
        );
    }

    #[test]
    fn tickets_awaiting_stock_detected_is_frozen() {
        frozen(
            TicketsAwaitingStockDetected {
                company_id: id(1),
                scale_id: id(2),
                scale_name: "Balança 1".into(),
                responsible_user_id: id(3),
                ticket_count: 4,
            },
            json!({
                "company_id": "00000000-0000-0000-0000-000000000001",
                "scale_id": "00000000-0000-0000-0000-000000000002",
                "scale_name": "Balança 1",
                "responsible_user_id": "00000000-0000-0000-0000-000000000003",
                "ticket_count": 4
            }),
            "TicketsAwaitingStockDetected",
        );
    }
}

#[cfg(test)]
mod qa_tests {
    use chrono::TimeZone;
    use serde_json::json;

    use super::*;
    use crate::Caller;
    use crate::events::EventEnvelope;

    fn exit_without_options() -> TicketStockRequested {
        TicketStockRequested {
            ticket_id: Uuid::from_u128(1),
            company_id: Uuid::from_u128(2),
            kind: TicketStockKind::Exit,
            product_id: Uuid::from_u128(3),
            owner_id: None,
            counterparty_id: None,
            harvest_id: None,
            quantity_grams: 1,
            occurred_at: Utc.with_ymd_and_hms(2026, 1, 2, 3, 4, 5).unwrap(),
        }
    }

    #[test]
    fn an_exit_without_owner_counterparty_or_harvest_serializes_exactly() {
        assert_eq!(
            serde_json::to_value(exit_without_options()).ok(),
            Some(json!({
                "ticket_id": "00000000-0000-0000-0000-000000000001",
                "company_id": "00000000-0000-0000-0000-000000000002",
                "kind": "exit",
                "product_id": "00000000-0000-0000-0000-000000000003",
                "owner_id": null,
                "counterparty_id": null,
                "harvest_id": null,
                "quantity_grams": 1,
                "occurred_at": "2026-01-02T03:04:05Z"
            }))
        );
    }

    #[test]
    fn missing_optional_fields_are_read_as_none() {
        let json = json!({
            "ticket_id": "00000000-0000-0000-0000-000000000001",
            "company_id": "00000000-0000-0000-0000-000000000002",
            "kind": "exit",
            "product_id": "00000000-0000-0000-0000-000000000003",
            "quantity_grams": 1,
            "occurred_at": "2026-01-02T03:04:05Z"
        });

        assert_eq!(
            serde_json::from_value::<TicketStockRequested>(json).ok(),
            Some(exit_without_options())
        );
    }

    #[test]
    fn an_unknown_kind_is_rejected() {
        let mut json = serde_json::to_value(exit_without_options()).unwrap();
        json["kind"] = json!("transfer");

        assert!(serde_json::from_value::<TicketStockRequested>(json).is_err());
    }

    #[test]
    fn the_envelopes_carry_the_type_and_decode_back() {
        let caller = Caller::system(None);
        let requested = EventEnvelope::new(&caller, &exit_without_options());
        let reversal = TicketStockReversalRequested {
            ticket_id: Uuid::from_u128(1),
            company_id: Uuid::from_u128(2),
            movement_id: Uuid::from_u128(3),
        };
        let reversal_envelope = EventEnvelope::new(&caller, &reversal);
        let alert = TicketsAwaitingStockDetected {
            company_id: Uuid::from_u128(2),
            scale_id: Uuid::from_u128(4),
            scale_name: "Balança 1".into(),
            responsible_user_id: Uuid::from_u128(5),
            ticket_count: 1,
        };
        let alert_envelope = EventEnvelope::new(&caller, &alert);

        assert_eq!(requested.event_type, "TicketStockRequested");
        assert_eq!(
            requested.decode::<TicketStockRequested>().ok(),
            Some(exit_without_options())
        );
        assert_eq!(reversal_envelope.event_type, "TicketStockReversalRequested");
        assert_eq!(
            reversal_envelope
                .decode::<TicketStockReversalRequested>()
                .ok(),
            Some(reversal)
        );
        assert_eq!(alert_envelope.event_type, "TicketsAwaitingStockDetected");
        assert_eq!(
            alert_envelope.decode::<TicketsAwaitingStockDetected>().ok(),
            Some(alert)
        );
    }
}
