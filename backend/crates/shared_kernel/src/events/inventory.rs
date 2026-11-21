use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Event;
use crate::value_objects::{MovementKind, TransferPurpose};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductPurged {
    pub product_id: Uuid,
    pub company_id: Uuid,
}

impl Event for ProductPurged {
    const TYPE: &'static str = "ProductPurged";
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
    #[serde(default)]
    pub reversed_kind: Option<MovementKind>,
    #[serde(default)]
    pub reversed_transfer_purpose: Option<TransferPurpose>,
    pub occurred_at: DateTime<Utc>,
    pub changes: Vec<BalanceChange>,
}

impl Event for MovementRegistered {
    const TYPE: &'static str = "MovementRegistered";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceChange {
    pub company_id: Uuid,
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub delta: i64,
}

macro_rules! ticket_answer {
    ($name:ident, $field:ident, $field_type:ty) => {
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        pub struct $name {
            pub ticket_id: Uuid,
            pub company_id: Uuid,
            pub $field: $field_type,
        }

        impl Event for $name {
            const TYPE: &'static str = stringify!($name);
        }
    };
}

ticket_answer!(TicketStockPosted, movement_id, Uuid);
ticket_answer!(TicketStockRejected, code, String);
ticket_answer!(TicketStockReversed, movement_id, Uuid);
ticket_answer!(TicketStockReversalRejected, code, String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurchaseRejected {
    pub purchase_id: Uuid,
    pub company_id: Uuid,
    pub code: String,
}

impl Event for PurchaseRejected {
    const TYPE: &'static str = "PurchaseRejected";
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use serde_json::json;

    use super::*;

    fn id(value: u128) -> Uuid {
        Uuid::from_u128(value)
    }

    fn product_purged() -> ProductPurged {
        ProductPurged {
            product_id: id(1),
            company_id: id(2),
        }
    }

    fn movement_registered() -> MovementRegistered {
        MovementRegistered {
            movement_id: id(1),
            company_id: id(2),
            product_id: id(3),
            category: "grain".into(),
            kind: MovementKind::Transfer,
            transfer_purpose: Some(TransferPurpose::Sale),
            counterparty_id: None,
            source_ticket_id: Some(id(4)),
            input_purchase_id: None,
            purchase_id: None,
            reverses_id: None,
            reversed_kind: None,
            reversed_transfer_purpose: None,
            occurred_at: Utc.with_ymd_and_hms(2026, 11, 21, 13, 30, 0).unwrap(),
            changes: vec![
                BalanceChange {
                    company_id: id(2),
                    product_id: id(3),
                    owner_id: None,
                    harvest_id: Some(id(5)),
                    delta: -1_000_000,
                },
                BalanceChange {
                    company_id: id(2),
                    product_id: id(3),
                    owner_id: Some(id(6)),
                    harvest_id: Some(id(5)),
                    delta: i64::MAX,
                },
            ],
        }
    }

    #[test]
    fn product_purged_serializes_to_its_exact_json() {
        assert_eq!(
            serde_json::to_value(product_purged()).ok(),
            Some(json!({
                "product_id": "00000000-0000-0000-0000-000000000001",
                "company_id": "00000000-0000-0000-0000-000000000002"
            }))
        );
        assert_eq!(ProductPurged::TYPE, "ProductPurged");
        const { assert!(!ProductPurged::SENSITIVE) };
    }

    #[test]
    fn product_purged_round_trips_through_json() {
        let json = serde_json::to_value(product_purged()).unwrap();

        assert_eq!(
            serde_json::from_value::<ProductPurged>(json).ok(),
            Some(product_purged())
        );
    }

    #[test]
    fn movement_registered_serializes_to_its_exact_json() {
        assert_eq!(
            serde_json::to_value(movement_registered()).ok(),
            Some(json!({
                "movement_id": "00000000-0000-0000-0000-000000000001",
                "company_id": "00000000-0000-0000-0000-000000000002",
                "product_id": "00000000-0000-0000-0000-000000000003",
                "category": "grain",
                "kind": "transfer",
                "transfer_purpose": "sale",
                "counterparty_id": null,
                "source_ticket_id": "00000000-0000-0000-0000-000000000004",
                "input_purchase_id": null,
                "purchase_id": null,
                "reverses_id": null,
                "reversed_kind": null,
                "reversed_transfer_purpose": null,
                "occurred_at": "2026-11-21T13:30:00Z",
                "changes": [
                    {
                        "company_id": "00000000-0000-0000-0000-000000000002",
                        "product_id": "00000000-0000-0000-0000-000000000003",
                        "owner_id": null,
                        "harvest_id": "00000000-0000-0000-0000-000000000005",
                        "delta": -1_000_000
                    },
                    {
                        "company_id": "00000000-0000-0000-0000-000000000002",
                        "product_id": "00000000-0000-0000-0000-000000000003",
                        "owner_id": "00000000-0000-0000-0000-000000000006",
                        "harvest_id": "00000000-0000-0000-0000-000000000005",
                        "delta": i64::MAX
                    }
                ]
            }))
        );
        assert_eq!(MovementRegistered::TYPE, "MovementRegistered");
        const { assert!(!MovementRegistered::SENSITIVE) };
    }

    #[test]
    fn a_reversal_carries_the_reversed_kind_and_purpose_in_its_exact_json() {
        let reversal = MovementRegistered {
            movement_id: id(7),
            kind: MovementKind::Reversal,
            transfer_purpose: None,
            reverses_id: Some(id(1)),
            reversed_kind: Some(MovementKind::Transfer),
            reversed_transfer_purpose: Some(TransferPurpose::Sale),
            changes: vec![],
            ..movement_registered()
        };

        let json = serde_json::to_value(&reversal).unwrap();

        assert_eq!(
            json,
            json!({
                "movement_id": "00000000-0000-0000-0000-000000000007",
                "company_id": "00000000-0000-0000-0000-000000000002",
                "product_id": "00000000-0000-0000-0000-000000000003",
                "category": "grain",
                "kind": "reversal",
                "transfer_purpose": null,
                "counterparty_id": null,
                "source_ticket_id": "00000000-0000-0000-0000-000000000004",
                "input_purchase_id": null,
                "purchase_id": null,
                "reverses_id": "00000000-0000-0000-0000-000000000001",
                "reversed_kind": "transfer",
                "reversed_transfer_purpose": "sale",
                "occurred_at": "2026-11-21T13:30:00Z",
                "changes": []
            })
        );
        assert_eq!(
            serde_json::from_value::<MovementRegistered>(json).ok(),
            Some(reversal)
        );
    }

    #[test]
    fn a_payload_without_the_reversal_fields_reads_them_as_none() {
        let mut json = serde_json::to_value(movement_registered()).unwrap();
        let object = json.as_object_mut().unwrap();
        object.remove("reversed_kind");
        object.remove("reversed_transfer_purpose");

        assert_eq!(
            serde_json::from_value::<MovementRegistered>(json).ok(),
            Some(movement_registered())
        );
    }

    #[test]
    fn movement_registered_round_trips_through_json() {
        let json = serde_json::to_value(movement_registered()).unwrap();

        assert_eq!(
            serde_json::from_value::<MovementRegistered>(json).ok(),
            Some(movement_registered())
        );
    }

    fn frozen<E: Event + std::fmt::Debug + PartialEq + Clone>(
        event: E,
        expected: serde_json::Value,
        name: &str,
    ) {
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_value::<E>(json).ok(), Some(event));
        assert_eq!(E::TYPE, name);
        assert!(!E::SENSITIVE);
    }

    #[test]
    fn the_ticket_answers_and_purchase_rejected_are_frozen() {
        let ids = json!({
            "ticket_id": "00000000-0000-0000-0000-000000000001",
            "company_id": "00000000-0000-0000-0000-000000000002"
        });
        let with = |key: &str, value: serde_json::Value| {
            let mut expected = ids.clone();
            expected[key] = value;
            expected
        };
        let movement = json!("00000000-0000-0000-0000-000000000003");

        frozen(
            TicketStockPosted {
                ticket_id: id(1),
                company_id: id(2),
                movement_id: id(3),
            },
            with("movement_id", movement.clone()),
            "TicketStockPosted",
        );
        frozen(
            TicketStockRejected {
                ticket_id: id(1),
                company_id: id(2),
                code: "insufficient_stock".into(),
            },
            with("code", json!("insufficient_stock")),
            "TicketStockRejected",
        );
        frozen(
            TicketStockReversed {
                ticket_id: id(1),
                company_id: id(2),
                movement_id: id(3),
            },
            with("movement_id", movement),
            "TicketStockReversed",
        );
        frozen(
            TicketStockReversalRejected {
                ticket_id: id(1),
                company_id: id(2),
                code: "movement_not_found".into(),
            },
            with("code", json!("movement_not_found")),
            "TicketStockReversalRejected",
        );
        frozen(
            PurchaseRejected {
                purchase_id: id(1),
                company_id: id(2),
                code: "owner_not_found".into(),
            },
            json!({
                "purchase_id": "00000000-0000-0000-0000-000000000001",
                "company_id": "00000000-0000-0000-0000-000000000002",
                "code": "owner_not_found"
            }),
            "PurchaseRejected",
        );
    }

    #[test]
    fn balance_change_round_trips_through_json() {
        let change = BalanceChange {
            company_id: id(1),
            product_id: id(2),
            owner_id: None,
            harvest_id: None,
            delta: 0,
        };
        let json = serde_json::to_value(&change).unwrap();

        assert_eq!(
            json,
            json!({
                "company_id": "00000000-0000-0000-0000-000000000001",
                "product_id": "00000000-0000-0000-0000-000000000002",
                "owner_id": null,
                "harvest_id": null,
                "delta": 0
            })
        );
        assert_eq!(
            serde_json::from_value::<BalanceChange>(json).ok(),
            Some(change)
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

    fn id(value: u128) -> Uuid {
        Uuid::from_u128(value)
    }

    fn reversal() -> MovementRegistered {
        MovementRegistered {
            movement_id: id(10),
            company_id: id(2),
            product_id: id(3),
            category: "input".into(),
            kind: MovementKind::Reversal,
            transfer_purpose: None,
            counterparty_id: Some(id(7)),
            source_ticket_id: None,
            input_purchase_id: Some(id(8)),
            purchase_id: Some(id(9)),
            reverses_id: Some(id(1)),
            reversed_kind: None,
            reversed_transfer_purpose: None,
            occurred_at: Utc.with_ymd_and_hms(2026, 1, 2, 3, 4, 5).unwrap(),
            changes: vec![],
        }
    }

    #[test]
    fn movement_registered_with_every_reference_and_no_purpose_serializes_exactly() {
        assert_eq!(
            serde_json::to_value(reversal()).ok(),
            Some(json!({
                "movement_id": "00000000-0000-0000-0000-00000000000a",
                "company_id": "00000000-0000-0000-0000-000000000002",
                "product_id": "00000000-0000-0000-0000-000000000003",
                "category": "input",
                "kind": "reversal",
                "transfer_purpose": null,
                "counterparty_id": "00000000-0000-0000-0000-000000000007",
                "source_ticket_id": null,
                "input_purchase_id": "00000000-0000-0000-0000-000000000008",
                "purchase_id": "00000000-0000-0000-0000-000000000009",
                "reverses_id": "00000000-0000-0000-0000-000000000001",
                "reversed_kind": null,
                "reversed_transfer_purpose": null,
                "occurred_at": "2026-01-02T03:04:05Z",
                "changes": []
            }))
        );
    }

    #[test]
    fn every_movement_kind_and_purpose_round_trips_in_the_event() {
        for kind in [
            MovementKind::Entry,
            MovementKind::Exit,
            MovementKind::Transfer,
            MovementKind::Adjustment,
            MovementKind::Loss,
            MovementKind::Reversal,
        ] {
            for purpose in [
                None,
                Some(TransferPurpose::Purchase),
                Some(TransferPurpose::Sale),
                Some(TransferPurpose::Correction),
            ] {
                let event = MovementRegistered {
                    kind,
                    transfer_purpose: purpose,
                    ..reversal()
                };
                let json = serde_json::to_value(&event).unwrap();
                assert_eq!(
                    serde_json::from_value::<MovementRegistered>(json).ok(),
                    Some(event)
                );
            }
        }
    }

    #[test]
    fn missing_optional_fields_are_read_as_none() {
        let json = json!({
            "movement_id": "00000000-0000-0000-0000-00000000000a",
            "company_id": "00000000-0000-0000-0000-000000000002",
            "product_id": "00000000-0000-0000-0000-000000000003",
            "category": "grain",
            "kind": "entry",
            "occurred_at": "2026-01-02T03:04:05Z",
            "changes": [{
                "company_id": "00000000-0000-0000-0000-000000000002",
                "product_id": "00000000-0000-0000-0000-000000000003",
                "delta": 5
            }]
        });

        let event = serde_json::from_value::<MovementRegistered>(json).unwrap();

        assert_eq!(event.transfer_purpose, None);
        assert_eq!(event.reverses_id, None);
        assert_eq!(event.changes[0].owner_id, None);
        assert_eq!(event.changes[0].harvest_id, None);
    }

    #[test]
    fn an_unknown_kind_is_rejected() {
        let mut json = serde_json::to_value(reversal()).unwrap();
        json["kind"] = json!("theft");

        assert!(serde_json::from_value::<MovementRegistered>(json).is_err());
    }

    #[test]
    fn the_envelopes_carry_the_type_and_decode_back() {
        let caller = Caller::system(None);
        let movement = EventEnvelope::new(&caller, &reversal());
        let purged = ProductPurged {
            product_id: id(1),
            company_id: id(2),
        };
        let purged_envelope = EventEnvelope::new(&caller, &purged);

        assert_eq!(movement.event_type, "MovementRegistered");
        assert_eq!(
            movement.decode::<MovementRegistered>().ok(),
            Some(reversal())
        );
        assert_eq!(purged_envelope.event_type, "ProductPurged");
        assert_eq!(purged_envelope.decode::<ProductPurged>().ok(), Some(purged));
    }
}

#[cfg(test)]
mod qa_wave_2_tests {
    use super::*;
    use crate::Caller;
    use crate::events::EventEnvelope;

    #[test]
    fn the_ticket_answers_carry_their_own_type_in_the_envelope() {
        let caller = Caller::system(None);
        let ticket_id = Uuid::from_u128(1);
        let company_id = Uuid::from_u128(2);
        let envelopes = [
            EventEnvelope::new(
                &caller,
                &TicketStockPosted {
                    ticket_id,
                    company_id,
                    movement_id: Uuid::from_u128(3),
                },
            ),
            EventEnvelope::new(
                &caller,
                &TicketStockRejected {
                    ticket_id,
                    company_id,
                    code: "insufficient_stock".into(),
                },
            ),
            EventEnvelope::new(
                &caller,
                &TicketStockReversed {
                    ticket_id,
                    company_id,
                    movement_id: Uuid::from_u128(3),
                },
            ),
            EventEnvelope::new(
                &caller,
                &TicketStockReversalRejected {
                    ticket_id,
                    company_id,
                    code: "movement_not_found".into(),
                },
            ),
            EventEnvelope::new(
                &caller,
                &PurchaseRejected {
                    purchase_id: Uuid::from_u128(4),
                    company_id,
                    code: "owner_not_found".into(),
                },
            ),
        ];

        assert_eq!(
            envelopes
                .iter()
                .map(|envelope| envelope.event_type.as_str())
                .collect::<Vec<_>>(),
            vec![
                "TicketStockPosted",
                "TicketStockRejected",
                "TicketStockReversed",
                "TicketStockReversalRejected",
                "PurchaseRejected"
            ]
        );
        assert!(envelopes[1].decode::<TicketStockPosted>().is_err());
        assert_eq!(
            envelopes[1].decode::<TicketStockRejected>().unwrap().code,
            "insufficient_stock"
        );
    }
}
