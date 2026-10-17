use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::value_objects::Channel;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserRegistered {
    pub user_id: Uuid,
    pub email: String,
    pub phone: String,
    pub confirmation_channel: Channel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserRemoved {
    pub user_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserPurged {
    pub user_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactChangeRequested {
    pub user_id: Uuid,
    pub channel: Channel,
    pub destination: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberAdded {
    pub company_id: Uuid,
    pub company_name: String,
    pub user_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanyRemoved {
    pub company_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanyPurgeRequested {
    pub purge_request_id: Uuid,
    pub company_id: Uuid,
    pub user_id: Uuid,
    pub channel: Channel,
    pub destination: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanyPurgeScheduled {
    pub company_id: Uuid,
    pub company_name: String,
    pub requested_by: Uuid,
    pub purge_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanyPurgeCanceled {
    pub company_id: Uuid,
    pub company_name: String,
    pub canceled_by: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanyExportRequested {
    pub purge_request_id: Uuid,
    pub company_id: Uuid,
    pub company_name: String,
    pub requested_by: Uuid,
    pub owner_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanyPurged {
    pub company_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartnerPurged {
    pub partner_id: Uuid,
    pub company_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartnerPaymentAccountChanged {
    pub company_id: Uuid,
    pub company_name: String,
    pub partner_id: Uuid,
    pub partner_name: String,
    pub account_id: Uuid,
    pub method: String,
    pub change: String,
    pub primary: bool,
    pub changed_by: Option<Uuid>,
}

impl_event!(
    UserRegistered,
    UserRemoved,
    UserPurged,
    ContactChangeRequested,
    MemberAdded,
    CompanyRemoved,
    CompanyPurgeRequested,
    CompanyPurgeScheduled,
    CompanyPurgeCanceled,
    CompanyExportRequested,
    CompanyPurged,
    PartnerPurged,
    PartnerPaymentAccountChanged,
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::assert_round_trip;

    #[test]
    fn every_party_event_round_trips_through_an_envelope() {
        let id = Uuid::now_v7;

        assert_round_trip(UserRegistered {
            user_id: id(),
            email: "maria@example.com".to_string(),
            phone: "+5514999999999".to_string(),
            confirmation_channel: Channel::WhatsApp,
        });
        assert_round_trip(UserRemoved { user_id: id() });
        assert_round_trip(UserPurged { user_id: id() });
        assert_round_trip(ContactChangeRequested {
            user_id: id(),
            channel: Channel::Email,
            destination: "nova@example.com".to_string(),
        });
        assert_round_trip(MemberAdded {
            company_id: id(),
            company_name: "Cerealista Boa Safra".to_string(),
            user_id: id(),
        });
        assert_round_trip(CompanyRemoved { company_id: id() });
        assert_round_trip(CompanyPurgeRequested {
            purge_request_id: id(),
            company_id: id(),
            user_id: id(),
            channel: Channel::Email,
            destination: "dono@example.com".to_string(),
        });
        assert_round_trip(CompanyPurgeScheduled {
            company_id: id(),
            company_name: "Fazenda Santa Rita".to_string(),
            requested_by: id(),
            purge_at: Utc::now(),
        });
        assert_round_trip(CompanyPurgeCanceled {
            company_id: id(),
            company_name: "Fazenda Santa Rita".to_string(),
            canceled_by: None,
        });
        assert_round_trip(CompanyExportRequested {
            purge_request_id: id(),
            company_id: id(),
            company_name: "Fazenda Santa Rita".to_string(),
            requested_by: id(),
            owner_ids: vec![id(), id()],
        });
        assert_round_trip(CompanyPurged { company_id: id() });
        assert_round_trip(PartnerPurged {
            partner_id: id(),
            company_id: id(),
        });
        assert_round_trip(PartnerPaymentAccountChanged {
            company_id: id(),
            company_name: "Fazenda Santa Rita".to_string(),
            partner_id: id(),
            partner_name: "João da Silva".to_string(),
            account_id: id(),
            method: "pix".to_string(),
            change: "added".to_string(),
            primary: true,
            changed_by: Some(id()),
        });
    }

    #[test]
    fn a_payment_account_change_without_its_author_decodes_as_none() {
        let payload = serde_json::json!({
            "company_id": Uuid::now_v7(),
            "company_name": "Fazenda Santa Rita",
            "partner_id": Uuid::now_v7(),
            "partner_name": "João da Silva",
            "account_id": Uuid::now_v7(),
            "method": "bank_account",
            "change": "updated",
            "primary": false,
        });

        let event: PartnerPaymentAccountChanged = serde_json::from_value(payload).unwrap();

        assert_eq!(event.changed_by, None);
    }

    #[test]
    fn missing_optional_field_decodes_as_none() {
        let company_id = Uuid::now_v7();
        let payload = serde_json::json!({
            "company_id": company_id,
            "company_name": "Fazenda Santa Rita",
        });

        let event: CompanyPurgeCanceled = serde_json::from_value(payload).unwrap();

        assert_eq!(event.canceled_by, None);
    }
}
