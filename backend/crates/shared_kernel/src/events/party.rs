use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Event;
use crate::value_objects::Channel;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserRegistered {
    pub user_id: Uuid,
    pub email: String,
    pub phone: String,
    pub confirmation_channel: Channel,
}

impl Event for UserRegistered {
    const TYPE: &'static str = "UserRegistered";
}

impl fmt::Debug for UserRegistered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UserRegistered")
            .field("user_id", &self.user_id)
            .field("confirmation_channel", &self.confirmation_channel)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserRemoved {
    pub user_id: Uuid,
}

impl Event for UserRemoved {
    const TYPE: &'static str = "UserRemoved";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserPurged {
    pub user_id: Uuid,
}

impl Event for UserPurged {
    const TYPE: &'static str = "UserPurged";
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserPurgeRequested {
    pub purge_request_id: Uuid,
    pub user_id: Uuid,
    pub channel: Channel,
    pub destination: String,
}

impl Event for UserPurgeRequested {
    const TYPE: &'static str = "UserPurgeRequested";
}

impl fmt::Debug for UserPurgeRequested {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UserPurgeRequested")
            .field("purge_request_id", &self.purge_request_id)
            .field("user_id", &self.user_id)
            .field("channel", &self.channel)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanyRemoved {
    pub company_id: Uuid,
}

impl Event for CompanyRemoved {
    const TYPE: &'static str = "CompanyRemoved";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartnerPurged {
    pub partner_id: Uuid,
    pub company_id: Uuid,
}

impl Event for PartnerPurged {
    const TYPE: &'static str = "PartnerPurged";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberAdded {
    pub company_id: Uuid,
    pub company_name: String,
    pub user_id: Uuid,
}

impl Event for MemberAdded {
    const TYPE: &'static str = "MemberAdded";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanyPurged {
    pub company_id: Uuid,
}

impl Event for CompanyPurged {
    const TYPE: &'static str = "CompanyPurged";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberRemoved {
    pub company_id: Uuid,
    pub user_id: Uuid,
}

impl Event for MemberRemoved {
    const TYPE: &'static str = "MemberRemoved";
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn member_added() -> MemberAdded {
        MemberAdded {
            company_id: Uuid::from_u128(1),
            company_name: "Fazenda Boa Vista".into(),
            user_id: Uuid::from_u128(2),
        }
    }

    #[test]
    fn member_added_serializes_to_its_exact_json() {
        assert_eq!(
            serde_json::to_value(member_added()).ok(),
            Some(json!({
                "company_id": "00000000-0000-0000-0000-000000000001",
                "company_name": "Fazenda Boa Vista",
                "user_id": "00000000-0000-0000-0000-000000000002"
            }))
        );
        assert_eq!(MemberAdded::TYPE, "MemberAdded");
        const { assert!(!MemberAdded::SENSITIVE) };
    }

    #[test]
    fn member_added_round_trips_through_json() {
        let json = serde_json::to_value(member_added()).unwrap();

        assert_eq!(
            serde_json::from_value::<MemberAdded>(json).ok(),
            Some(member_added())
        );
    }

    fn member_removed() -> MemberRemoved {
        MemberRemoved {
            company_id: Uuid::from_u128(1),
            user_id: Uuid::from_u128(2),
        }
    }

    #[test]
    fn member_removed_serializes_to_its_exact_json() {
        assert_eq!(
            serde_json::to_value(member_removed()).ok(),
            Some(json!({
                "company_id": "00000000-0000-0000-0000-000000000001",
                "user_id": "00000000-0000-0000-0000-000000000002"
            }))
        );
        assert_eq!(MemberRemoved::TYPE, "MemberRemoved");
        const { assert!(!MemberRemoved::SENSITIVE) };
    }

    #[test]
    fn company_purged_serializes_to_its_exact_json_and_round_trips() {
        let event = CompanyPurged {
            company_id: Uuid::from_u128(1),
        };
        let json = serde_json::to_value(&event).unwrap();

        assert_eq!(
            json,
            json!({ "company_id": "00000000-0000-0000-0000-000000000001" })
        );
        assert_eq!(
            serde_json::from_value::<CompanyPurged>(json).ok(),
            Some(event)
        );
        assert_eq!(CompanyPurged::TYPE, "CompanyPurged");
        const { assert!(!CompanyPurged::SENSITIVE) };
    }

    #[test]
    fn member_removed_round_trips_through_json() {
        let json = serde_json::to_value(member_removed()).unwrap();

        assert_eq!(
            serde_json::from_value::<MemberRemoved>(json).ok(),
            Some(member_removed())
        );
    }

    #[test]
    fn user_registered_debug_hides_email_and_phone() {
        let event = UserRegistered {
            user_id: Uuid::now_v7(),
            email: "ana@example.com".into(),
            phone: "+5514999999999".into(),
            confirmation_channel: Channel::Email,
        };

        let output = format!("{event:?}");

        assert!(!output.contains("ana@example.com"));
        assert!(!output.contains("5514999999999"));
    }

    #[test]
    fn user_registered_serializes_its_channel_as_text() {
        let user_id = Uuid::now_v7();
        let event = UserRegistered {
            user_id,
            email: "ana@example.com".into(),
            phone: "+5514999999999".into(),
            confirmation_channel: Channel::WhatsApp,
        };

        assert_eq!(
            serde_json::to_value(&event).ok(),
            Some(json!({
                "user_id": user_id,
                "email": "ana@example.com",
                "phone": "+5514999999999",
                "confirmation_channel": "whatsapp"
            }))
        );
    }

    #[test]
    fn user_removed_payload_has_the_user_id() {
        let user_id = Uuid::now_v7();

        assert_eq!(
            serde_json::to_value(UserRemoved { user_id }).ok(),
            Some(json!({ "user_id": user_id }))
        );
    }

    #[test]
    fn user_purged_payload_has_the_user_id() {
        let user_id = Uuid::now_v7();

        assert_eq!(
            serde_json::to_value(UserPurged { user_id }).ok(),
            Some(json!({ "user_id": user_id }))
        );
    }

    #[test]
    fn user_purge_requested_payload_has_the_request_and_destination() {
        let purge_request_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();

        assert_eq!(
            serde_json::to_value(UserPurgeRequested {
                purge_request_id,
                user_id,
                channel: Channel::Email,
                destination: "ana@example.com".into(),
            })
            .ok(),
            Some(json!({
                "purge_request_id": purge_request_id,
                "user_id": user_id,
                "channel": "email",
                "destination": "ana@example.com"
            }))
        );
    }

    #[test]
    fn user_purge_requested_debug_hides_the_destination() {
        let event = UserPurgeRequested {
            purge_request_id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            channel: Channel::WhatsApp,
            destination: "+5514999999999".into(),
        };

        assert!(!format!("{event:?}").contains("+5514999999999"));
    }

    #[test]
    fn company_removed_payload_has_the_company_id() {
        let company_id = Uuid::now_v7();

        assert_eq!(
            serde_json::to_value(CompanyRemoved { company_id }).ok(),
            Some(json!({ "company_id": company_id }))
        );
    }

    #[test]
    fn partner_purged_payload_has_partner_and_company() {
        let partner_id = Uuid::now_v7();
        let company_id = Uuid::now_v7();

        assert_eq!(
            serde_json::to_value(PartnerPurged {
                partner_id,
                company_id
            })
            .ok(),
            Some(json!({ "partner_id": partner_id, "company_id": company_id }))
        );
    }

    #[test]
    fn user_registered_reads_its_payload() {
        let user_id = Uuid::now_v7();

        let event = serde_json::from_value::<UserRegistered>(json!({
            "user_id": user_id,
            "email": "ana@example.com",
            "phone": "+5514999999999",
            "confirmation_channel": "email"
        }))
        .ok();

        assert_eq!(
            event.map(|e| (e.user_id, e.confirmation_channel)),
            Some((user_id, Channel::Email))
        );
    }
}

#[cfg(test)]
mod qa_tests {
    use super::*;
    use crate::Caller;
    use crate::events::EventEnvelope;

    #[test]
    fn member_added_envelope_carries_its_type_and_decodes_back() {
        let event = MemberAdded {
            company_id: Uuid::from_u128(1),
            company_name: "Armazém São José".into(),
            user_id: Uuid::from_u128(2),
        };

        let envelope = EventEnvelope::new(&Caller::system(None), &event);

        assert_eq!(envelope.event_type, "MemberAdded");
        assert_eq!(envelope.decode::<MemberAdded>().ok(), Some(event));
    }
}
