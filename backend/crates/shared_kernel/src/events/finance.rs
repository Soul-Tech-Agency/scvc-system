use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Event;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurchaseRegistered {
    pub purchase_id: Uuid,
    pub company_id: Uuid,
    pub producer_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub occurred_at: DateTime<Utc>,
}

impl Event for PurchaseRegistered {
    const TYPE: &'static str = "PurchaseRegistered";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputPurchaseRegistered {
    pub input_purchase_id: Uuid,
    pub company_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub items: Vec<InputPurchaseItem>,
}

impl Event for InputPurchaseRegistered {
    const TYPE: &'static str = "InputPurchaseRegistered";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputPurchaseItem {
    pub product_id: Uuid,
    pub quantity: i64,
    pub cost: i64,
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
    fn purchase_registered_is_frozen() {
        frozen(
            PurchaseRegistered {
                purchase_id: id(1),
                company_id: id(2),
                producer_id: id(3),
                product_id: id(4),
                harvest_id: None,
                quantity: 60_000_000,
                occurred_at: Utc.with_ymd_and_hms(2026, 10, 13, 3, 0, 0).unwrap(),
            },
            json!({
                "purchase_id": "00000000-0000-0000-0000-000000000001",
                "company_id": "00000000-0000-0000-0000-000000000002",
                "producer_id": "00000000-0000-0000-0000-000000000003",
                "product_id": "00000000-0000-0000-0000-000000000004",
                "harvest_id": null,
                "quantity": 60_000_000,
                "occurred_at": "2026-10-13T03:00:00Z"
            }),
            "PurchaseRegistered",
        );
    }

    #[test]
    fn input_purchase_registered_is_frozen() {
        frozen(
            InputPurchaseRegistered {
                input_purchase_id: id(1),
                company_id: id(2),
                occurred_at: Utc.with_ymd_and_hms(2026, 10, 13, 3, 0, 0).unwrap(),
                items: vec![
                    InputPurchaseItem {
                        product_id: id(3),
                        quantity: 2_000_000,
                        cost: 1_200_000,
                    },
                    InputPurchaseItem {
                        product_id: id(4),
                        quantity: 10,
                        cost: 0,
                    },
                ],
            },
            json!({
                "input_purchase_id": "00000000-0000-0000-0000-000000000001",
                "company_id": "00000000-0000-0000-0000-000000000002",
                "occurred_at": "2026-10-13T03:00:00Z",
                "items": [
                    { "product_id": "00000000-0000-0000-0000-000000000003", "quantity": 2_000_000, "cost": 1_200_000 },
                    { "product_id": "00000000-0000-0000-0000-000000000004", "quantity": 10, "cost": 0 }
                ]
            }),
            "InputPurchaseRegistered",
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

    #[test]
    fn a_purchase_with_a_harvest_serializes_it_and_a_missing_harvest_reads_as_none() {
        let purchase = PurchaseRegistered {
            purchase_id: Uuid::from_u128(1),
            company_id: Uuid::from_u128(2),
            producer_id: Uuid::from_u128(3),
            product_id: Uuid::from_u128(4),
            harvest_id: Some(Uuid::from_u128(5)),
            quantity: 1,
            occurred_at: Utc.with_ymd_and_hms(2026, 1, 2, 3, 0, 0).unwrap(),
        };
        let json = serde_json::to_value(&purchase).unwrap();
        assert_eq!(json["harvest_id"], "00000000-0000-0000-0000-000000000005");

        let mut without = json.clone();
        without.as_object_mut().unwrap().remove("harvest_id");
        assert_eq!(
            serde_json::from_value::<PurchaseRegistered>(without)
                .unwrap()
                .harvest_id,
            None
        );
    }

    #[test]
    fn an_input_purchase_without_items_round_trips() {
        let purchase = InputPurchaseRegistered {
            input_purchase_id: Uuid::from_u128(1),
            company_id: Uuid::from_u128(2),
            occurred_at: Utc.with_ymd_and_hms(2026, 1, 2, 3, 0, 0).unwrap(),
            items: Vec::new(),
        };
        let json = serde_json::to_value(&purchase).unwrap();

        assert_eq!(json["items"], json!([]));
        assert_eq!(
            serde_json::from_value::<InputPurchaseRegistered>(json).ok(),
            Some(purchase)
        );
    }

    #[test]
    fn the_envelopes_carry_the_type_and_decode_back() {
        let caller = Caller::system(None);
        let purchase = PurchaseRegistered {
            purchase_id: Uuid::from_u128(1),
            company_id: Uuid::from_u128(2),
            producer_id: Uuid::from_u128(3),
            product_id: Uuid::from_u128(4),
            harvest_id: None,
            quantity: 1,
            occurred_at: Utc.with_ymd_and_hms(2026, 1, 2, 3, 0, 0).unwrap(),
        };
        let input = InputPurchaseRegistered {
            input_purchase_id: Uuid::from_u128(1),
            company_id: Uuid::from_u128(2),
            occurred_at: Utc.with_ymd_and_hms(2026, 1, 2, 3, 0, 0).unwrap(),
            items: vec![InputPurchaseItem {
                product_id: Uuid::from_u128(3),
                quantity: 1,
                cost: 1,
            }],
        };

        let purchase_envelope = EventEnvelope::new(&caller, &purchase);
        let input_envelope = EventEnvelope::new(&caller, &input);

        assert_eq!(purchase_envelope.event_type, "PurchaseRegistered");
        assert_eq!(
            purchase_envelope.decode::<PurchaseRegistered>().ok(),
            Some(purchase)
        );
        assert_eq!(input_envelope.event_type, "InputPurchaseRegistered");
        assert_eq!(
            input_envelope.decode::<InputPurchaseRegistered>().ok(),
            Some(input)
        );
    }
}
