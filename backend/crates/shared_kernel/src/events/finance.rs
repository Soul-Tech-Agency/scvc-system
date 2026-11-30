use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputPurchaseItem {
    pub product_id: Uuid,
    pub quantity: i64,
    pub cost: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputPurchaseRegistered {
    pub input_purchase_id: Uuid,
    pub company_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub items: Vec<InputPurchaseItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WithholdingTaxPaymentChanged {
    pub company_id: Uuid,
    pub tax_id: Uuid,
    pub tax_name: String,
    pub previous_payee_id: Uuid,
    pub previous_payee_name: Option<String>,
    pub payee_id: Uuid,
    pub payee_name: Option<String>,
    pub previous_due_day: i16,
    pub due_day: i16,
    pub changed_by: Option<Uuid>,
    #[serde(default)]
    pub previous_due_day_adjustment: Option<String>,
    #[serde(default)]
    pub due_day_adjustment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurchaseRequestExpenseChanged {
    pub company_id: Uuid,
    pub purchase_request_id: Uuid,
    pub origin: String,
    pub origin_id: Uuid,
    pub amount: i64,
    pub recorded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarvestSurplus {
    pub product_id: Uuid,
    pub quantity: i64,
    pub ticket_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarvestClosed {
    pub closing_id: Uuid,
    pub company_id: Uuid,
    pub harvest_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub surplus: Vec<HarvestSurplus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WithholdingCompetenceStale {
    pub company_id: Uuid,
    pub purchase_ids: Vec<Uuid>,
    pub cause: String,
    pub requested_by: Option<Uuid>,
    pub request_id: Option<Uuid>,
    #[serde(default)]
    pub replay: bool,
}

impl WithholdingCompetenceStale {
    pub const CAUSES: &'static [&'static str] = &["document", "fiscal_note", "apply_busy"];
    pub const MAX_PURCHASES: usize = 500;
}

impl_event!(
    PurchaseRegistered,
    InputPurchaseRegistered,
    WithholdingTaxPaymentChanged,
    PurchaseRequestExpenseChanged,
    HarvestClosed,
    WithholdingCompetenceStale
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::Caller;
    use crate::events::{EventEnvelope, assert_round_trip};

    #[test]
    fn a_withholding_tax_payment_changed_event_without_adjustment_still_reads() {
        let stored = serde_json::json!({
            "company_id": Uuid::now_v7(),
            "tax_id": Uuid::now_v7(),
            "tax_name": "Funrural",
            "previous_payee_id": Uuid::now_v7(),
            "previous_payee_name": "Receita Federal",
            "payee_id": Uuid::now_v7(),
            "payee_name": null,
            "previous_due_day": 20,
            "due_day": 25,
            "changed_by": null,
        });

        let event: WithholdingTaxPaymentChanged = serde_json::from_value(stored).unwrap();

        assert_eq!(event.tax_name, "Funrural");
        assert_eq!((event.previous_due_day, event.due_day), (20, 25));
        assert_eq!(event.previous_due_day_adjustment, None);
        assert_eq!(event.due_day_adjustment, None);
    }

    #[test]
    fn every_finance_event_round_trips_through_an_envelope() {
        assert_round_trip(PurchaseRegistered {
            purchase_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            producer_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            harvest_id: Some(Uuid::now_v7()),
            quantity: i64::MAX,
            occurred_at: Utc::now(),
        });
        assert_round_trip(InputPurchaseRegistered {
            input_purchase_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            occurred_at: Utc::now(),
            items: vec![InputPurchaseItem {
                product_id: Uuid::now_v7(),
                quantity: 10,
                cost: 150_000,
            }],
        });
        assert_round_trip(WithholdingTaxPaymentChanged {
            company_id: Uuid::now_v7(),
            tax_id: Uuid::now_v7(),
            tax_name: "Funrural".to_string(),
            previous_payee_id: Uuid::now_v7(),
            previous_payee_name: None,
            payee_id: Uuid::now_v7(),
            payee_name: Some("Receita Federal".to_string()),
            previous_due_day: 20,
            due_day: 31,
            changed_by: Some(Uuid::now_v7()),
            previous_due_day_adjustment: Some("previous_business_day".to_string()),
            due_day_adjustment: Some("none".to_string()),
        });
        assert_round_trip(PurchaseRequestExpenseChanged {
            company_id: Uuid::now_v7(),
            purchase_request_id: Uuid::now_v7(),
            origin: "input_purchase".to_string(),
            origin_id: Uuid::now_v7(),
            amount: 41_000,
            recorded: true,
        });
        assert_round_trip(PurchaseRequestExpenseChanged {
            company_id: Uuid::now_v7(),
            purchase_request_id: Uuid::now_v7(),
            origin: "title".to_string(),
            origin_id: Uuid::now_v7(),
            amount: i64::MAX,
            recorded: false,
        });
        assert_round_trip(HarvestClosed {
            closing_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            harvest_id: Uuid::now_v7(),
            occurred_at: Utc::now(),
            surplus: vec![HarvestSurplus {
                product_id: Uuid::now_v7(),
                quantity: 21_399_000,
                ticket_ids: vec![Uuid::now_v7(), Uuid::now_v7()],
            }],
        });
        assert_round_trip(WithholdingCompetenceStale {
            company_id: Uuid::now_v7(),
            purchase_ids: vec![Uuid::now_v7(), Uuid::now_v7()],
            cause: "document".to_string(),
            requested_by: Some(Uuid::now_v7()),
            request_id: Some(Uuid::now_v7()),
            replay: false,
        });
        assert_round_trip(WithholdingCompetenceStale {
            company_id: Uuid::now_v7(),
            purchase_ids: Vec::new(),
            cause: "fiscal_note".to_string(),
            requested_by: None,
            request_id: None,
            replay: true,
        });
    }

    #[test]
    fn a_withholding_competence_stale_has_a_stable_type_causes_and_payload_names() {
        use crate::events::Event;

        let event = WithholdingCompetenceStale {
            company_id: Uuid::nil(),
            purchase_ids: vec![Uuid::nil()],
            cause: "fiscal_note".to_string(),
            requested_by: None,
            request_id: None,
            replay: true,
        };

        assert_eq!(
            WithholdingCompetenceStale::TYPE,
            "WithholdingCompetenceStale"
        );
        const { assert!(!WithholdingCompetenceStale::SENSITIVE) };
        assert_eq!(WithholdingCompetenceStale::MAX_PURCHASES, 500);
        assert_eq!(
            WithholdingCompetenceStale::CAUSES,
            &["document", "fiscal_note", "apply_busy"]
        );
        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            serde_json::json!({
                "company_id": Uuid::nil(),
                "purchase_ids": [Uuid::nil()],
                "cause": "fiscal_note",
                "requested_by": null,
                "request_id": null,
                "replay": true
            })
        );
    }

    #[test]
    fn an_old_withholding_competence_stale_without_replay_decodes_as_a_live_change() {
        let payload = serde_json::json!({
            "company_id": Uuid::nil(),
            "purchase_ids": [Uuid::nil()],
            "cause": "document",
            "requested_by": null,
            "request_id": null
        });

        let event: WithholdingCompetenceStale = serde_json::from_value(payload).unwrap();

        assert!(!event.replay);
        assert_eq!(event.purchase_ids, vec![Uuid::nil()]);
    }

    #[test]
    fn a_purchase_request_expense_changed_has_the_json_types_of_the_catalog() {
        let envelope = EventEnvelope::new(
            &Caller::system(None),
            &PurchaseRequestExpenseChanged {
                company_id: Uuid::now_v7(),
                purchase_request_id: Uuid::now_v7(),
                origin: "title".to_string(),
                origin_id: Uuid::now_v7(),
                amount: 41_000,
                recorded: false,
            },
        );

        assert_eq!(envelope.event_type, "PurchaseRequestExpenseChanged");
        assert!(!envelope.sensitive);
        for key in ["company_id", "purchase_request_id", "origin", "origin_id"] {
            assert!(envelope.payload[key].is_string(), "{key}");
        }
        assert!(envelope.payload["amount"].is_i64());
        assert!(envelope.payload["recorded"].is_boolean());
        assert_eq!(envelope.payload.as_object().unwrap().len(), 6);
    }

    #[test]
    fn a_purchase_request_expense_changed_requires_every_field() {
        let payload = serde_json::json!({
            "company_id": Uuid::now_v7(),
            "purchase_request_id": Uuid::now_v7(),
            "origin": "input_purchase",
            "origin_id": Uuid::now_v7(),
            "amount": 41_000,
            "recorded": true,
        });
        assert!(serde_json::from_value::<PurchaseRequestExpenseChanged>(payload.clone()).is_ok());

        for key in payload.as_object().unwrap().keys() {
            let mut without = payload.clone();
            without.as_object_mut().unwrap().remove(key);

            assert!(
                serde_json::from_value::<PurchaseRequestExpenseChanged>(without).is_err(),
                "{key}"
            );
        }
    }
}
