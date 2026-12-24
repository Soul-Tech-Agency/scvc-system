use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::value_objects::Channel;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserRegistered {
    pub user_id: Uuid,
    #[serde(default)]
    pub email: Option<String>,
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
pub struct MemberRemoved {
    pub company_id: Uuid,
    pub user_id: Uuid,
    pub removed_at: DateTime<Utc>,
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
pub struct CompanyAssistantDisabled {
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
    MemberRemoved,
    CompanyRemoved,
    CompanyPurgeRequested,
    CompanyPurgeScheduled,
    CompanyPurgeCanceled,
    CompanyExportRequested,
    CompanyPurged,
    CompanyAssistantDisabled,
    PartnerPurged,
    PartnerPaymentAccountChanged,
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::Caller;
    use crate::events::{EventEnvelope, assert_round_trip};

    #[test]
    fn every_party_event_round_trips_through_an_envelope() {
        let id = Uuid::now_v7;

        assert_round_trip(UserRegistered {
            user_id: id(),
            email: Some("maria@example.com".to_string()),
            phone: "+5514999999999".to_string(),
            confirmation_channel: Channel::WhatsApp,
        });
        assert_round_trip(UserRegistered {
            user_id: id(),
            email: None,
            phone: "+5514988888888".to_string(),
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
        assert_round_trip(MemberRemoved {
            company_id: id(),
            user_id: id(),
            removed_at: Utc::now(),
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
        assert_round_trip(CompanyAssistantDisabled { company_id: id() });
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
    fn a_member_removed_carries_the_company_the_user_and_the_time() {
        let event = MemberRemoved {
            company_id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            removed_at: "2026-12-24T10:00:00Z".parse().unwrap(),
        };

        let envelope = EventEnvelope::new(&Caller::system(None), &event);

        assert_eq!(envelope.event_type, "MemberRemoved");
        assert_eq!(
            envelope.payload,
            serde_json::json!({
                "company_id": event.company_id,
                "user_id": event.user_id,
                "removed_at": "2026-12-24T10:00:00Z",
            })
        );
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
    fn a_user_registered_stored_with_the_email_as_a_string_still_decodes() {
        let user_id = Uuid::now_v7();
        let stored = serde_json::json!({
            "id": "0192f1a0-0000-7000-8000-000000000001",
            "event_type": "UserRegistered",
            "occurred_at": "2026-10-14T19:00:00Z",
            "request_id": null,
            "actor": { "kind": "anonymous" },
            "sensitive": false,
            "payload": {
                "user_id": user_id,
                "email": "maria@example.com",
                "phone": "+5514999999999",
                "confirmation_channel": "email",
            },
        });

        let envelope: EventEnvelope = serde_json::from_value(stored).unwrap();
        let event = envelope.decode::<UserRegistered>().unwrap();

        assert_eq!(
            event,
            UserRegistered {
                user_id,
                email: Some("maria@example.com".to_string()),
                phone: "+5514999999999".to_string(),
                confirmation_channel: Channel::Email,
            }
        );
    }

    #[test]
    fn a_user_registered_without_an_email_decodes_as_none() {
        let user_id = Uuid::now_v7();

        for payload in [
            serde_json::json!({
                "user_id": user_id,
                "email": null,
                "phone": "+5514999999999",
                "confirmation_channel": "whatsapp",
            }),
            serde_json::json!({
                "user_id": user_id,
                "phone": "+5514999999999",
                "confirmation_channel": "whatsapp",
            }),
        ] {
            let event: UserRegistered = serde_json::from_value(payload).unwrap();

            assert_eq!(event.email, None);
            assert_eq!(event.confirmation_channel, Channel::WhatsApp);
        }
    }

    #[test]
    fn a_user_registered_keeps_the_email_key_in_its_payload() {
        let with = EventEnvelope::new(
            &Caller::system(None),
            &UserRegistered {
                user_id: Uuid::now_v7(),
                email: Some("maria@example.com".to_string()),
                phone: "+5514999999999".to_string(),
                confirmation_channel: Channel::Email,
            },
        );
        let without = EventEnvelope::new(
            &Caller::system(None),
            &UserRegistered {
                user_id: Uuid::now_v7(),
                email: None,
                phone: "+5514999999999".to_string(),
                confirmation_channel: Channel::WhatsApp,
            },
        );

        assert_eq!(with.payload["email"], "maria@example.com");
        assert!(without.payload["email"].is_null());
        assert!(without.payload.as_object().unwrap().contains_key("email"));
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
