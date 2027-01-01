use std::fmt;

use chrono::{DateTime, NaiveDate, Utc};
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
    /// The received note the purchase was started from; without one, the message doesn't have it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fiscal_invoice_id: Option<Uuid>,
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
    /// The receipt that brought these goods. `None` when the whole purchase enters the stock at its
    /// register, and in an event written before the field.
    #[serde(default)]
    pub input_receipt_id: Option<Uuid>,
    pub company_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub items: Vec<InputPurchaseItem>,
}

/// A purchase of supplies registered from a received note, whose goods may still be to come. It says
/// nothing of the stock: `InputPurchaseRegistered` does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputPurchaseOpenedFromNote {
    pub input_purchase_id: Uuid,
    pub company_id: Uuid,
    pub fiscal_invoice_id: Uuid,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountPeriodClosed {
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub month: NaiveDate,
    pub close_id: Uuid,
    pub occurred_at: DateTime<Utc>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountPeriodReopened {
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub months: Vec<NaiveDate>,
    pub company_months: Vec<NaiveDate>,
    pub reopened_by: Uuid,
    pub reason: String,
    pub occurred_at: DateTime<Utc>,
    #[serde(default)]
    pub account_name: Option<String>,
}

impl fmt::Debug for AccountPeriodReopened {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AccountPeriodReopened")
            .field("company_id", &self.company_id)
            .field("account_id", &self.account_id)
            .field("months", &self.months)
            .field("company_months", &self.company_months)
            .field("reopened_by", &self.reopened_by)
            .field("reason", &"..")
            .field("occurred_at", &self.occurred_at)
            .field("account_name", &self.account_name)
            .finish_non_exhaustive()
    }
}

impl_event!(
    PurchaseRegistered,
    InputPurchaseRegistered,
    InputPurchaseOpenedFromNote,
    WithholdingTaxPaymentChanged,
    PurchaseRequestExpenseChanged,
    HarvestClosed,
    WithholdingCompetenceStale,
    AccountPeriodClosed,
    AccountPeriodReopened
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
    fn an_input_purchase_registered_event_without_a_receipt_still_reads() {
        let stored = serde_json::json!({
            "input_purchase_id": Uuid::now_v7(),
            "company_id": Uuid::now_v7(),
            "occurred_at": Utc::now(),
            "items": [],
        });

        let event: InputPurchaseRegistered = serde_json::from_value(stored).unwrap();

        assert_eq!(event.input_receipt_id, None);
    }

    fn purchase_registered(fiscal_invoice_id: Option<Uuid>) -> PurchaseRegistered {
        PurchaseRegistered {
            purchase_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            producer_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            harvest_id: Some(Uuid::now_v7()),
            quantity: i64::MAX,
            occurred_at: Utc::now(),
            fiscal_invoice_id,
        }
    }

    #[test]
    fn a_purchase_message_without_the_note_still_decodes() {
        let purchase = purchase_registered(None);
        let stored = serde_json::to_value(&purchase).unwrap();

        assert!(stored.get("fiscal_invoice_id").is_none());
        assert_eq!(
            serde_json::from_value::<PurchaseRegistered>(stored).unwrap(),
            purchase
        );
    }

    #[test]
    fn every_finance_event_round_trips_through_an_envelope() {
        for fiscal_invoice_id in [None, Some(Uuid::now_v7())] {
            assert_round_trip(purchase_registered(fiscal_invoice_id));
        }
        for input_receipt_id in [None, Some(Uuid::now_v7())] {
            assert_round_trip(InputPurchaseRegistered {
                input_purchase_id: Uuid::now_v7(),
                input_receipt_id,
                company_id: Uuid::now_v7(),
                occurred_at: Utc::now(),
                items: vec![InputPurchaseItem {
                    product_id: Uuid::now_v7(),
                    quantity: 10,
                    cost: 150_000,
                }],
            });
        }
        assert_round_trip(InputPurchaseOpenedFromNote {
            input_purchase_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            fiscal_invoice_id: Uuid::now_v7(),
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
                quantity: 20_799_000,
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

    fn day(year: i32, month: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, 1).unwrap()
    }

    #[test]
    fn the_account_period_events_round_trip_through_an_envelope() {
        assert_round_trip(AccountPeriodClosed {
            company_id: Uuid::now_v7(),
            account_id: Uuid::now_v7(),
            month: day(2026, 10),
            close_id: Uuid::now_v7(),
            occurred_at: Utc::now(),
        });
        assert_round_trip(AccountPeriodReopened {
            company_id: Uuid::now_v7(),
            account_id: Uuid::now_v7(),
            months: vec![day(2026, 10), day(2026, 11)],
            company_months: vec![day(2026, 11)],
            reopened_by: Uuid::now_v7(),
            reason: "Lançamento de tarifa esquecido.".to_string(),
            occurred_at: Utc::now(),
            account_name: None,
        });
        assert_round_trip(AccountPeriodReopened {
            company_id: Uuid::now_v7(),
            account_id: Uuid::now_v7(),
            months: vec![day(2026, 12)],
            company_months: Vec::new(),
            reopened_by: Uuid::now_v7(),
            reason: "Extrato corrigido pelo banco.".to_string(),
            occurred_at: Utc::now(),
            account_name: None,
        });
    }

    #[test]
    fn an_account_period_closed_has_a_stable_type_and_the_catalog_payload() {
        use crate::events::Event;

        let occurred_at = DateTime::parse_from_rfc3339("2026-11-03T13:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let event = AccountPeriodClosed {
            company_id: Uuid::nil(),
            account_id: Uuid::nil(),
            month: day(2026, 10),
            close_id: Uuid::nil(),
            occurred_at,
        };

        assert_eq!(AccountPeriodClosed::TYPE, "AccountPeriodClosed");
        const { assert!(!AccountPeriodClosed::SENSITIVE) };
        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            serde_json::json!({
                "company_id": Uuid::nil(),
                "account_id": Uuid::nil(),
                "month": "2026-10-01",
                "close_id": Uuid::nil(),
                "occurred_at": "2026-11-03T13:00:00Z"
            })
        );
    }

    #[test]
    fn an_account_period_reopened_has_a_stable_type_and_the_catalog_payload() {
        use crate::events::Event;

        let occurred_at = DateTime::parse_from_rfc3339("2026-12-02T18:30:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let event = AccountPeriodReopened {
            company_id: Uuid::nil(),
            account_id: Uuid::nil(),
            months: vec![day(2026, 10), day(2026, 11)],
            company_months: vec![day(2026, 10)],
            reopened_by: Uuid::nil(),
            reason: "Tarifa lançada no mês errado.".to_string(),
            occurred_at,
            account_name: None,
        };

        assert_eq!(AccountPeriodReopened::TYPE, "AccountPeriodReopened");
        const { assert!(!AccountPeriodReopened::SENSITIVE) };
        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            serde_json::json!({
                "company_id": Uuid::nil(),
                "account_id": Uuid::nil(),
                "months": ["2026-10-01", "2026-11-01"],
                "company_months": ["2026-10-01"],
                "reopened_by": Uuid::nil(),
                "reason": "Tarifa lançada no mês errado.",
                "occurred_at": "2026-12-02T18:30:00Z",
                "account_name": null
            })
        );
    }

    #[test]
    fn an_account_period_reopened_never_shows_its_reason_in_debug() {
        let event = AccountPeriodReopened {
            company_id: Uuid::nil(),
            account_id: Uuid::nil(),
            months: vec![day(2026, 10)],
            company_months: Vec::new(),
            reopened_by: Uuid::nil(),
            reason: "Tarifa lançada no mês errado.".to_string(),
            occurred_at: Utc::now(),
            account_name: None,
        };

        let debug = format!("{event:?}");

        assert!(!debug.contains("Tarifa lançada no mês errado."));
        assert!(debug.contains("2026-10-01"));
    }

    #[test]
    fn an_account_period_reopened_round_trips_with_its_account_name() {
        let event = AccountPeriodReopened {
            company_id: Uuid::now_v7(),
            account_id: Uuid::now_v7(),
            months: vec![day(2026, 10)],
            company_months: vec![day(2026, 10)],
            reopened_by: Uuid::now_v7(),
            reason: "Tarifa lançada no mês errado.".to_string(),
            occurred_at: Utc::now(),
            account_name: Some("Sicredi conta movimento".to_string()),
        };

        assert_eq!(
            serde_json::to_value(&event).unwrap()["account_name"],
            "Sicredi conta movimento"
        );
        assert!(format!("{event:?}").contains("Sicredi conta movimento"));
        assert_round_trip(event);
    }

    #[test]
    fn an_old_account_period_reopened_without_account_name_decodes_as_none() {
        let stored = serde_json::json!({
            "company_id": Uuid::nil(),
            "account_id": Uuid::nil(),
            "months": ["2026-10-01"],
            "company_months": [],
            "reopened_by": Uuid::nil(),
            "reason": "Tarifa lançada no mês errado.",
            "occurred_at": "2026-12-02T18:30:00Z"
        });

        let event: AccountPeriodReopened = serde_json::from_value(stored).unwrap();

        assert_eq!(event.account_name, None);
        assert_eq!(event.months, vec![day(2026, 10)]);
    }

    #[test]
    fn the_account_period_events_require_every_field() {
        let closed = serde_json::json!({
            "company_id": Uuid::nil(),
            "account_id": Uuid::nil(),
            "month": "2026-10-01",
            "close_id": Uuid::nil(),
            "occurred_at": "2026-11-03T13:00:00Z"
        });
        let reopened = serde_json::json!({
            "company_id": Uuid::nil(),
            "account_id": Uuid::nil(),
            "months": ["2026-10-01"],
            "company_months": [],
            "reopened_by": Uuid::nil(),
            "reason": "Tarifa lançada no mês errado.",
            "occurred_at": "2026-12-02T18:30:00Z"
        });
        assert!(serde_json::from_value::<AccountPeriodClosed>(closed.clone()).is_ok());
        assert!(serde_json::from_value::<AccountPeriodReopened>(reopened.clone()).is_ok());

        for key in closed.as_object().unwrap().keys() {
            let mut without = closed.clone();
            without.as_object_mut().unwrap().remove(key);
            assert!(
                serde_json::from_value::<AccountPeriodClosed>(without).is_err(),
                "{key}"
            );
        }
        for key in reopened.as_object().unwrap().keys() {
            let mut without = reopened.clone();
            without.as_object_mut().unwrap().remove(key);
            assert!(
                serde_json::from_value::<AccountPeriodReopened>(without).is_err(),
                "{key}"
            );
        }
    }
}
