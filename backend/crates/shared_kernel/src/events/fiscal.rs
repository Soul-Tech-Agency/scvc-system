use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertificateExpiryDetected {
    pub company_id: Uuid,
    pub company_name: String,
    pub expires_at: DateTime<Utc>,
    pub days_left: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiscalNoteChanged {
    pub company_id: Uuid,
    pub invoice_id: Uuid,
    pub access_key: Option<String>,
    pub direction: String,
    pub status: String,
    pub operation: Option<String>,
    pub operation_id: Option<Uuid>,
    pub version: i64,
    #[serde(default)]
    pub issued_on: Option<NaiveDate>,
    #[serde(default)]
    pub replay: bool,
    #[serde(default)]
    pub sale_basis: Option<String>,
    #[serde(default)]
    pub sale_part_contract_id: Option<Uuid>,
}

impl FiscalNoteChanged {
    pub const DIRECTIONS: &'static [&'static str] = &["issued", "received"];
    pub const STATUSES: &'static [&'static str] = &["active", "inactive", "purged"];
    pub const OPERATIONS: &'static [&'static str] = &[
        "sale",
        "purchase",
        "freight",
        "input_purchase",
        "title",
        "purchase_ticket",
    ];
    pub const SALE_BASES: &'static [&'static str] = &["ticket", "sacas"];
}

impl_event!(CertificateExpiryDetected, FiscalNoteChanged);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::assert_round_trip;

    #[test]
    fn certificate_expiry_detected_round_trips_through_an_envelope() {
        assert_round_trip(CertificateExpiryDetected {
            company_id: Uuid::now_v7(),
            company_name: "Cerealista Boa Safra".to_string(),
            expires_at: Utc::now(),
            days_left: 15,
        });
    }

    #[test]
    fn fiscal_note_changed_round_trips_through_an_envelope() {
        assert_round_trip(FiscalNoteChanged {
            company_id: Uuid::now_v7(),
            invoice_id: Uuid::now_v7(),
            access_key: Some("35260512345678000199550010000000011123456784".to_string()),
            direction: "received".to_string(),
            status: "active".to_string(),
            operation: Some("title".to_string()),
            operation_id: Some(Uuid::now_v7()),
            version: 3,
            issued_on: NaiveDate::from_ymd_opt(2026, 5, 14),
            replay: true,
            sale_basis: None,
            sale_part_contract_id: None,
        });
        assert_round_trip(FiscalNoteChanged {
            company_id: Uuid::now_v7(),
            invoice_id: Uuid::now_v7(),
            access_key: None,
            direction: "issued".to_string(),
            status: "active".to_string(),
            operation: Some("sale".to_string()),
            operation_id: Some(Uuid::now_v7()),
            version: 2,
            issued_on: NaiveDate::from_ymd_opt(2026, 12, 11),
            replay: false,
            sale_basis: Some("sacas".to_string()),
            sale_part_contract_id: Some(Uuid::now_v7()),
        });
        assert_round_trip(FiscalNoteChanged {
            company_id: Uuid::now_v7(),
            invoice_id: Uuid::now_v7(),
            access_key: None,
            direction: "issued".to_string(),
            status: "inactive".to_string(),
            operation: None,
            operation_id: None,
            version: 1,
            issued_on: None,
            replay: false,
            sale_basis: None,
            sale_part_contract_id: None,
        });
    }

    #[test]
    fn fiscal_note_changed_has_a_stable_type_and_payload_names() {
        use crate::events::Event;

        let event = FiscalNoteChanged {
            company_id: Uuid::nil(),
            invoice_id: Uuid::nil(),
            access_key: None,
            direction: "received".to_string(),
            status: "purged".to_string(),
            operation: None,
            operation_id: None,
            version: 7,
            issued_on: NaiveDate::from_ymd_opt(2026, 5, 14),
            replay: true,
            sale_basis: Some("ticket".to_string()),
            sale_part_contract_id: None,
        };

        assert_eq!(FiscalNoteChanged::TYPE, "FiscalNoteChanged");
        const { assert!(!FiscalNoteChanged::SENSITIVE) };
        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            serde_json::json!({
                "company_id": Uuid::nil(),
                "invoice_id": Uuid::nil(),
                "access_key": null,
                "direction": "received",
                "status": "purged",
                "operation": null,
                "operation_id": null,
                "version": 7,
                "issued_on": "2026-05-14",
                "replay": true,
                "sale_basis": "ticket",
                "sale_part_contract_id": null
            })
        );
        assert!(FiscalNoteChanged::STATUSES.contains(&event.status.as_str()));
        assert!(FiscalNoteChanged::DIRECTIONS.contains(&event.direction.as_str()));
        assert!(FiscalNoteChanged::OPERATIONS.contains(&"title"));
        assert!(FiscalNoteChanged::OPERATIONS.contains(&"purchase_ticket"));
    }

    #[test]
    fn sale_bases_are_ticket_and_sacas() {
        assert_eq!(FiscalNoteChanged::SALE_BASES, &["ticket", "sacas"]);
    }

    #[test]
    fn an_old_fiscal_note_changed_without_issued_on_nor_replay_decodes_as_a_live_change() {
        let payload = serde_json::json!({
            "company_id": Uuid::nil(),
            "invoice_id": Uuid::nil(),
            "access_key": null,
            "direction": "received",
            "status": "active",
            "operation": "purchase",
            "operation_id": Uuid::nil(),
            "version": 4
        });

        let event: FiscalNoteChanged = serde_json::from_value(payload).unwrap();

        assert_eq!(event.issued_on, None);
        assert!(!event.replay);
        assert_eq!(event.version, 4);
    }

    #[test]
    fn an_old_fiscal_note_changed_without_a_sale_basis_nor_part_decodes_with_none() {
        let payload = serde_json::json!({
            "company_id": Uuid::nil(),
            "invoice_id": Uuid::nil(),
            "access_key": null,
            "direction": "issued",
            "status": "active",
            "operation": "sale",
            "operation_id": Uuid::nil(),
            "version": 3,
            "issued_on": "2026-11-30",
            "replay": true
        });

        let event: FiscalNoteChanged = serde_json::from_value(payload).unwrap();

        assert_eq!(event.sale_basis, None);
        assert_eq!(event.sale_part_contract_id, None);
        assert!(event.replay);
    }

    #[test]
    fn a_fiscal_note_changed_payload_with_an_unknown_field_still_decodes() {
        let payload = serde_json::json!({
            "company_id": Uuid::nil(),
            "invoice_id": Uuid::nil(),
            "access_key": null,
            "direction": "issued",
            "status": "inactive",
            "operation": null,
            "operation_id": null,
            "version": 2,
            "issued_on": "2026-05-14",
            "replay": false,
            "added_later": 1
        });

        let event: FiscalNoteChanged = serde_json::from_value(payload).unwrap();

        assert_eq!(event.issued_on, NaiveDate::from_ymd_opt(2026, 5, 14));
    }
}
