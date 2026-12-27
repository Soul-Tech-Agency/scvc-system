use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanyExportReady {
    pub export_id: Uuid,
    pub company_id: Uuid,
    pub company_name: String,
    pub requested_by: Uuid,
    pub owner_ids: Vec<Uuid>,
    pub expires_at: DateTime<Utc>,
    #[serde(default)]
    pub owners_can_download: bool,
}

impl_event!(CompanyExportReady);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::assert_round_trip;

    #[test]
    fn company_export_ready_round_trips_through_an_envelope() {
        assert_round_trip(CompanyExportReady {
            export_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            company_name: "Fazenda Santa Rita".to_string(),
            requested_by: Uuid::now_v7(),
            owner_ids: vec![Uuid::now_v7()],
            expires_at: Utc::now(),
            owners_can_download: true,
        });
    }

    #[test]
    fn a_company_export_ready_stored_before_the_field_does_not_open_it_to_the_owners() {
        let ready: CompanyExportReady = serde_json::from_value(serde_json::json!({
            "export_id": Uuid::now_v7(),
            "company_id": Uuid::now_v7(),
            "company_name": "Fazenda Santa Rita",
            "requested_by": Uuid::now_v7(),
            "owner_ids": [Uuid::now_v7()],
            "expires_at": Utc::now(),
        }))
        .unwrap();

        assert!(!ready.owners_can_download);
    }
}
