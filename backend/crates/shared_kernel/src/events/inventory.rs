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
    fn movement_registered_round_trips_through_json() {
        let json = serde_json::to_value(movement_registered()).unwrap();

        assert_eq!(
            serde_json::from_value::<MovementRegistered>(json).ok(),
            Some(movement_registered())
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
