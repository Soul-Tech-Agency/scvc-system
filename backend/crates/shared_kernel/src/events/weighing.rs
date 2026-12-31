use std::fmt;

use chrono::{DateTime, NaiveDate, Utc};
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
    #[serde(default)]
    pub impurity_grams: Option<i64>,
    /// A person left the ticket "Sem safra": the stock picks no harvest. Absent in older events.
    #[serde(default)]
    pub without_harvest: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketStockReversalRequested {
    pub ticket_id: Uuid,
    pub company_id: Uuid,
    pub movement_id: Uuid,
    #[serde(default)]
    pub residue_movement_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketsAwaitingStockDetected {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub ticket_count: i64,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketAwaitingLinkDetected {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub ticket_id: Uuid,
    pub scale_code: String,
    pub second_weighing_at: DateTime<Utc>,
    pub producer_name: Option<String>,
    pub missing_product: Option<MissingProduct>,
    pub missing_producer: Option<MissingProducer>,
    pub held: bool,
    #[serde(default)]
    pub owner_to_confirm: bool,
}

impl fmt::Debug for TicketAwaitingLinkDetected {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TicketAwaitingLinkDetected")
            .field("company_id", &self.company_id)
            .field("scale_id", &self.scale_id)
            .field("responsible_user_id", &self.responsible_user_id)
            .field("ticket_id", &self.ticket_id)
            .field("second_weighing_at", &self.second_weighing_at)
            .field("held", &self.held)
            .field("owner_to_confirm", &self.owner_to_confirm)
            .finish_non_exhaustive()
    }
}

impl Event for TicketAwaitingLinkDetected {
    const TYPE: &'static str = "TicketAwaitingLinkDetected";
    const SENSITIVE: bool = true;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingProduct {
    pub code: String,
    pub name: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingProducer {
    pub code: Option<String>,
}

impl fmt::Debug for MissingProducer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MissingProducer")
            .field("has_code", &self.code.is_some())
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AwaitingSummaryReason {
    CatchUp,
    Night,
    Ceiling,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketsAwaitingLinkSummarized {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub reason: AwaitingSummaryReason,
    pub ticket_count: i64,
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub product_codes: Vec<MissingProduct>,
    pub product_code_count: i64,
    pub producer_code_count: i64,
    #[serde(default)]
    pub ceiling_window_start: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScaleReviewKind {
    #[default]
    Removal,
    Change,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketScaleRemovalToReview {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub ticket_id: Uuid,
    pub scale_code: String,
    #[serde(default)]
    pub kind: ScaleReviewKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScaleAutoReversalCapReached {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub daily_cap: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScaleAutoReversalsSummarized {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub day: NaiveDate,
    pub ticket_count: i64,
    pub scale_codes: Vec<String>,
}

impl_event!(
    TicketStockRequested,
    TicketStockReversalRequested,
    TicketsAwaitingStockDetected,
    TicketsAwaitingLinkSummarized,
    TicketScaleRemovalToReview,
    ScaleAutoReversalCapReached,
    ScaleAutoReversalsSummarized,
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::Caller;
    use crate::events::{EventEnvelope, assert_round_trip};

    fn ticket_awaiting_link_detected() -> TicketAwaitingLinkDetected {
        TicketAwaitingLinkDetected {
            owner_to_confirm: false,
            company_id: Uuid::now_v7(),
            scale_id: Uuid::now_v7(),
            scale_name: "Balança 1".to_string(),
            responsible_user_id: Uuid::now_v7(),
            ticket_id: Uuid::now_v7(),
            scale_code: "4512".to_string(),
            second_weighing_at: Utc::now(),
            producer_name: Some("João da Silva".to_string()),
            missing_product: Some(MissingProduct {
                code: "SOJA01".to_string(),
                name: Some("Soja".to_string()),
            }),
            missing_producer: Some(MissingProducer {
                code: Some("12345678909".to_string()),
            }),
            held: false,
        }
    }

    #[test]
    fn weighing_events_written_before_their_newer_fields_have_none_of_them() {
        let requested: TicketStockRequested = serde_json::from_value(serde_json::json!({
            "ticket_id": Uuid::now_v7(),
            "company_id": Uuid::now_v7(),
            "kind": TicketStockKind::Entry,
            "product_id": Uuid::now_v7(),
            "owner_id": null,
            "counterparty_id": null,
            "harvest_id": null,
            "quantity_grams": 1_000,
            "occurred_at": Utc::now(),
        }))
        .unwrap();
        let reversal: TicketStockReversalRequested = serde_json::from_value(serde_json::json!({
            "ticket_id": Uuid::now_v7(),
            "company_id": Uuid::now_v7(),
            "movement_id": Uuid::now_v7(),
        }))
        .unwrap();
        let mut payload = serde_json::to_value(ticket_awaiting_link_detected()).unwrap();
        payload.as_object_mut().unwrap().remove("owner_to_confirm");
        let detected: TicketAwaitingLinkDetected = serde_json::from_value(payload).unwrap();

        assert_eq!(requested.impurity_grams, None);
        assert!(!requested.without_harvest);
        assert_eq!(reversal.residue_movement_id, None);
        assert!(!detected.owner_to_confirm);
    }

    #[test]
    fn a_review_notice_without_a_kind_is_a_removal() {
        let notice: TicketScaleRemovalToReview = serde_json::from_value(serde_json::json!({
            "company_id": Uuid::now_v7(),
            "scale_id": Uuid::now_v7(),
            "scale_name": "Balança 1",
            "responsible_user_id": Uuid::now_v7(),
            "ticket_id": Uuid::now_v7(),
            "scale_code": "2148",
        }))
        .unwrap();

        assert_eq!(notice.kind, ScaleReviewKind::Removal);
    }

    #[test]
    fn every_weighing_event_round_trips_through_an_envelope() {
        let id = Uuid::now_v7;

        assert_round_trip(TicketStockRequested {
            impurity_grams: None,
            without_harvest: true,
            ticket_id: id(),
            company_id: id(),
            kind: TicketStockKind::Exit,
            product_id: id(),
            owner_id: None,
            counterparty_id: Some(id()),
            harvest_id: None,
            quantity_grams: 32_450_000,
            occurred_at: Utc::now(),
        });
        assert_round_trip(TicketStockReversalRequested {
            residue_movement_id: None,
            ticket_id: id(),
            company_id: id(),
            movement_id: id(),
        });
        assert_round_trip(TicketsAwaitingStockDetected {
            company_id: id(),
            scale_id: id(),
            scale_name: "Balança 1".to_string(),
            responsible_user_id: id(),
            ticket_count: 3,
        });
        assert_round_trip(ticket_awaiting_link_detected());
        assert_round_trip(TicketScaleRemovalToReview {
            company_id: id(),
            scale_id: id(),
            scale_name: "Balança 1".to_string(),
            responsible_user_id: id(),
            ticket_id: id(),
            scale_code: "2148".to_string(),
            kind: ScaleReviewKind::Change,
        });
        assert_round_trip(ScaleAutoReversalCapReached {
            company_id: id(),
            scale_id: id(),
            scale_name: "Balança 1".to_string(),
            daily_cap: 3,
        });
        assert_round_trip(ScaleAutoReversalsSummarized {
            company_id: id(),
            scale_id: id(),
            scale_name: "Balança 1".to_string(),
            responsible_user_id: id(),
            day: NaiveDate::from_ymd_opt(2026, 12, 13).unwrap(),
            ticket_count: 2,
            scale_codes: vec!["2148".to_string(), "2149".to_string()],
        });
        assert_round_trip(TicketAwaitingLinkDetected {
            producer_name: None,
            missing_product: None,
            missing_producer: Some(MissingProducer { code: None }),
            held: true,
            ..ticket_awaiting_link_detected()
        });
        assert_round_trip(TicketsAwaitingLinkSummarized {
            company_id: id(),
            scale_id: id(),
            scale_name: "Balança 1".to_string(),
            responsible_user_id: id(),
            reason: AwaitingSummaryReason::CatchUp,
            ticket_count: 12,
            from: Utc::now(),
            to: Utc::now(),
            product_codes: vec![MissingProduct {
                code: "MILHO".to_string(),
                name: None,
            }],
            product_code_count: 1,
            producer_code_count: 4,
            ceiling_window_start: None,
        });
        assert_round_trip(TicketsAwaitingLinkSummarized {
            company_id: id(),
            scale_id: id(),
            scale_name: "Balança 1".to_string(),
            responsible_user_id: id(),
            reason: AwaitingSummaryReason::Ceiling,
            ticket_count: 3,
            from: Utc::now(),
            to: Utc::now(),
            product_codes: Vec::new(),
            product_code_count: 0,
            producer_code_count: 1,
            ceiling_window_start: Some(Utc::now()),
        });
    }

    #[test]
    fn ticket_awaiting_link_detected_is_sensitive_and_its_debug_hides_personal_data() {
        let event = ticket_awaiting_link_detected();
        let envelope = EventEnvelope::new(&Caller::system(None), &event);
        let debug = format!("{event:?}");

        assert!(envelope.sensitive);
        assert!(!debug.contains("João"));
        assert!(!debug.contains("12345678909"));
    }

    #[test]
    fn a_summary_stored_without_the_ceiling_window_decodes_without_it() {
        let mut payload = serde_json::to_value(TicketsAwaitingLinkSummarized {
            company_id: Uuid::now_v7(),
            scale_id: Uuid::now_v7(),
            scale_name: "Balança 1".to_string(),
            responsible_user_id: Uuid::now_v7(),
            reason: AwaitingSummaryReason::Night,
            ticket_count: 4,
            from: Utc::now(),
            to: Utc::now(),
            product_codes: Vec::new(),
            product_code_count: 0,
            producer_code_count: 0,
            ceiling_window_start: None,
        })
        .unwrap();
        payload
            .as_object_mut()
            .unwrap()
            .remove("ceiling_window_start");

        let decoded: TicketsAwaitingLinkSummarized = serde_json::from_value(payload).unwrap();

        assert_eq!(decoded.ceiling_window_start, None);
    }

    #[test]
    fn awaiting_summary_reasons_serialize_in_snake_case() {
        assert_eq!(
            serde_json::to_value([
                AwaitingSummaryReason::CatchUp,
                AwaitingSummaryReason::Night,
                AwaitingSummaryReason::Ceiling,
            ])
            .unwrap(),
            serde_json::json!(["catch_up", "night", "ceiling"])
        );
    }
}
