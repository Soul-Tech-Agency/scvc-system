use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurchaseApprovalRequested {
    pub company_id: Uuid,
    pub company_name: String,
    pub purchase_request_id: Uuid,
    pub number: String,
    pub item: String,
    pub store_name: String,
    pub amount: i64,
    pub quote_count: i32,
    pub lowest: Option<bool>,
    pub reason: Option<String>,
    pub chosen_by: Option<Uuid>,
    pub recipient_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurchaseApprovalDecided {
    pub company_id: Uuid,
    pub company_name: String,
    pub purchase_request_id: Uuid,
    pub number: String,
    pub item: String,
    pub store_name: String,
    pub amount: i64,
    pub decision: String,
    pub note: Option<String>,
    pub decided_by: Uuid,
    pub recipient_id: Uuid,
}

impl_event!(PurchaseApprovalRequested, PurchaseApprovalDecided);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::Caller;
    use crate::events::{Event, EventEnvelope, assert_round_trip};

    #[test]
    fn every_procurement_event_round_trips_through_an_envelope() {
        let id = Uuid::now_v7;

        assert_round_trip(PurchaseApprovalRequested {
            company_id: id(),
            company_name: "Fazenda Santa Rita".to_string(),
            purchase_request_id: id(),
            number: "012/2026".to_string(),
            item: "10 Saco Cimento CP-II 50 kg".to_string(),
            store_name: "Loja B".to_string(),
            amount: 41_000,
            quote_count: 3,
            lowest: Some(false),
            reason: Some("Entrega no mesmo dia".to_string()),
            chosen_by: Some(id()),
            recipient_ids: vec![id(), id()],
        });
        assert_round_trip(PurchaseApprovalRequested {
            company_id: id(),
            company_name: "Cerealista Boa Safra".to_string(),
            purchase_request_id: id(),
            number: "001/2026".to_string(),
            item: "1 Rolamento 6205".to_string(),
            store_name: "Loja A".to_string(),
            amount: 0,
            quote_count: 0,
            lowest: None,
            reason: None,
            chosen_by: None,
            recipient_ids: Vec::new(),
        });
        assert_round_trip(PurchaseApprovalDecided {
            company_id: id(),
            company_name: "Fazenda Santa Rita".to_string(),
            purchase_request_id: id(),
            number: "012/2026".to_string(),
            item: "10 Saco Cimento CP-II 50 kg".to_string(),
            store_name: "Loja B".to_string(),
            amount: 41_000,
            decision: "approved".to_string(),
            note: None,
            decided_by: id(),
            recipient_id: id(),
        });
        assert_round_trip(PurchaseApprovalDecided {
            company_id: id(),
            company_name: "Fazenda Santa Rita".to_string(),
            purchase_request_id: id(),
            number: "013/2026".to_string(),
            item: "2 Pneu 1000x20".to_string(),
            store_name: "Loja C".to_string(),
            amount: i64::MAX,
            decision: "rejected".to_string(),
            note: Some("Comprar na próxima semana".to_string()),
            decided_by: id(),
            recipient_id: id(),
        });
    }

    #[test]
    fn an_approval_request_without_a_quote_or_a_reason_decodes_the_missing_options_as_none() {
        let payload = serde_json::json!({
            "company_id": Uuid::now_v7(),
            "company_name": "Fazenda Santa Rita",
            "purchase_request_id": Uuid::now_v7(),
            "number": "012/2026",
            "item": "10 Saco Cimento CP-II 50 kg",
            "store_name": "Loja B",
            "amount": 41_000,
            "quote_count": 0,
            "recipient_ids": [],
        });

        let event: PurchaseApprovalRequested = serde_json::from_value(payload).unwrap();

        assert_eq!(event.lowest, None);
        assert_eq!(event.reason, None);
        assert_eq!(event.chosen_by, None);
    }

    fn requested(chosen: bool) -> PurchaseApprovalRequested {
        PurchaseApprovalRequested {
            company_id: Uuid::now_v7(),
            company_name: "Fazenda Santa Rita".to_string(),
            purchase_request_id: Uuid::now_v7(),
            number: "012/2026".to_string(),
            item: "10 Saco Cimento CP-II 50 kg".to_string(),
            store_name: "Loja B".to_string(),
            amount: 41_000,
            quote_count: 3,
            lowest: chosen.then_some(false),
            reason: chosen.then(|| "Entrega no mesmo dia".to_string()),
            chosen_by: chosen.then(Uuid::now_v7),
            recipient_ids: vec![Uuid::now_v7()],
        }
    }

    fn decided(noted: bool) -> PurchaseApprovalDecided {
        PurchaseApprovalDecided {
            company_id: Uuid::now_v7(),
            company_name: "Fazenda Santa Rita".to_string(),
            purchase_request_id: Uuid::now_v7(),
            number: "012/2026".to_string(),
            item: "10 Saco Cimento CP-II 50 kg".to_string(),
            store_name: "Loja B".to_string(),
            amount: 41_000,
            decision: "rejected".to_string(),
            note: noted.then(|| "Comprar na próxima semana".to_string()),
            decided_by: Uuid::now_v7(),
            recipient_id: Uuid::now_v7(),
        }
    }

    fn payload_of<E: Event>(event: &E) -> serde_json::Value {
        EventEnvelope::new(&Caller::system(None), event).payload
    }

    #[test]
    fn the_approval_request_payload_has_the_json_types_of_the_catalog() {
        let full = payload_of(&requested(true));
        let bare = payload_of(&requested(false));

        for key in [
            "company_id",
            "company_name",
            "purchase_request_id",
            "number",
            "item",
            "store_name",
            "reason",
            "chosen_by",
        ] {
            assert!(full[key].is_string(), "{key}");
        }
        assert_eq!(full["number"], "012/2026");
        assert!(full["amount"].is_i64());
        assert!(full["quote_count"].is_i64());
        assert!(full["lowest"].is_boolean());
        assert!(
            full["recipient_ids"]
                .as_array()
                .unwrap()
                .iter()
                .all(|id| id.is_string())
        );
        for key in ["lowest", "reason", "chosen_by"] {
            assert!(bare[key].is_null(), "{key}");
            assert!(bare.as_object().unwrap().contains_key(key), "{key}");
        }
    }

    #[test]
    fn the_decision_payload_has_the_json_types_of_the_catalog() {
        let full = payload_of(&decided(true));
        let bare = payload_of(&decided(false));

        for key in [
            "company_id",
            "company_name",
            "purchase_request_id",
            "number",
            "item",
            "store_name",
            "decision",
            "note",
            "decided_by",
            "recipient_id",
        ] {
            assert!(full[key].is_string(), "{key}");
        }
        assert!(full["amount"].is_i64());
        assert!(bare["note"].is_null());
        assert!(bare.as_object().unwrap().contains_key("note"));
    }

    #[test]
    fn the_approval_request_requires_every_field_but_the_three_optional_ones() {
        let payload = payload_of(&requested(true));

        for key in payload.as_object().unwrap().keys() {
            let mut without = payload.clone();
            without.as_object_mut().unwrap().remove(key);
            let decoded = serde_json::from_value::<PurchaseApprovalRequested>(without);

            let optional = ["lowest", "reason", "chosen_by"].contains(&key.as_str());
            assert_eq!(decoded.is_ok(), optional, "{key}");
        }
    }

    #[test]
    fn the_decision_requires_every_field_but_the_note() {
        let payload = payload_of(&decided(true));

        for key in payload.as_object().unwrap().keys() {
            let mut without = payload.clone();
            without.as_object_mut().unwrap().remove(key);
            let decoded = serde_json::from_value::<PurchaseApprovalDecided>(without);

            assert_eq!(decoded.is_ok(), key == "note", "{key}");
        }
    }

    #[test]
    fn a_wrong_type_in_an_approval_payload_is_refused() {
        for (key, value) in [
            ("amount", serde_json::json!("41000")),
            ("quote_count", serde_json::json!(2.5)),
            ("lowest", serde_json::json!("yes")),
            ("recipient_ids", serde_json::json!("not a list")),
        ] {
            let mut payload = payload_of(&requested(true));
            payload[key] = value;

            assert!(
                serde_json::from_value::<PurchaseApprovalRequested>(payload).is_err(),
                "{key}"
            );
        }
    }

    #[test]
    fn the_approval_events_are_not_sensitive_and_carry_their_types() {
        let requested = EventEnvelope::new(&Caller::system(None), &requested(true));
        let decided = EventEnvelope::new(&Caller::system(None), &decided(true));

        assert_eq!(PurchaseApprovalRequested::TYPE, "PurchaseApprovalRequested");
        assert_eq!(PurchaseApprovalDecided::TYPE, "PurchaseApprovalDecided");
        assert_eq!(requested.event_type, "PurchaseApprovalRequested");
        assert_eq!(decided.event_type, "PurchaseApprovalDecided");
        assert!(!requested.sensitive);
        assert!(!decided.sensitive);
    }

    #[test]
    fn a_decision_without_a_note_decodes_it_as_none() {
        let payload = serde_json::json!({
            "company_id": Uuid::now_v7(),
            "company_name": "Fazenda Santa Rita",
            "purchase_request_id": Uuid::now_v7(),
            "number": "012/2026",
            "item": "10 Saco Cimento CP-II 50 kg",
            "store_name": "Loja B",
            "amount": 41_000,
            "decision": "approved",
            "decided_by": Uuid::now_v7(),
            "recipient_id": Uuid::now_v7(),
        });

        let event: PurchaseApprovalDecided = serde_json::from_value(payload).unwrap();

        assert_eq!(event.note, None);
    }
}
