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
    use crate::events::assert_round_trip;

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
