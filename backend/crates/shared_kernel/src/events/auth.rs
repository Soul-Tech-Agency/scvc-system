use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Event;
use crate::value_objects::{Channel, LoginCodePurpose};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserConfirmed {
    pub user_id: Uuid,
}

impl Event for UserConfirmed {
    const TYPE: &'static str = "UserConfirmed";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserPurgeConfirmed {
    pub purge_request_id: Uuid,
    pub user_id: Uuid,
}

impl Event for UserPurgeConfirmed {
    const TYPE: &'static str = "UserPurgeConfirmed";
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactVerified {
    pub user_id: Uuid,
    pub channel: Channel,
    pub destination: String,
}

impl Event for ContactVerified {
    const TYPE: &'static str = "ContactVerified";
}

impl fmt::Debug for ContactVerified {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ContactVerified")
            .field("user_id", &self.user_id)
            .field("channel", &self.channel)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginCodeRequested {
    pub user_id: Uuid,
    pub purpose: LoginCodePurpose,
    pub channel: Channel,
    pub destination: String,
    pub code: String,
    pub expires_at: DateTime<Utc>,
}

impl Event for LoginCodeRequested {
    const TYPE: &'static str = "LoginCodeRequested";
    const SENSITIVE: bool = true;
}

impl fmt::Debug for LoginCodeRequested {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoginCodeRequested")
            .field("user_id", &self.user_id)
            .field("purpose", &self.purpose)
            .field("channel", &self.channel)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_purge_confirmed_payload_has_the_request_and_the_user() {
        let purge_request_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();

        assert_eq!(
            serde_json::to_value(UserPurgeConfirmed {
                purge_request_id,
                user_id
            })
            .ok(),
            Some(serde_json::json!({ "purge_request_id": purge_request_id, "user_id": user_id }))
        );
    }

    fn event() -> LoginCodeRequested {
        LoginCodeRequested {
            user_id: Uuid::now_v7(),
            purpose: LoginCodePurpose::SignUp,
            channel: Channel::Email,
            destination: "ana@example.com".into(),
            code: "987654".into(),
            expires_at: Utc::now(),
        }
    }

    #[test]
    fn contact_verified_debug_hides_the_destination() {
        let event = ContactVerified {
            user_id: Uuid::now_v7(),
            channel: Channel::Email,
            destination: "ana@example.com".into(),
        };

        let output = format!("{event:?}");

        assert!(!output.contains("ana@example.com"));
        assert_eq!(
            serde_json::to_value(&event)
                .ok()
                .and_then(|v| v.get("channel").cloned()),
            Some(serde_json::json!("email"))
        );
    }

    #[test]
    fn login_code_requested_debug_hides_code_and_destination() {
        let output = format!("{:?}", event());

        assert!(!output.contains("987654"));
        assert!(!output.contains("ana@example.com"));
    }

    #[test]
    fn login_code_requested_serializes_purpose_as_text() {
        let value = serde_json::to_value(event()).ok();

        assert_eq!(
            value.as_ref().and_then(|v| v.get("purpose")),
            Some(&serde_json::json!("sign_up"))
        );
    }

    #[test]
    fn user_confirmed_payload_has_the_user_id() {
        let user_id = Uuid::now_v7();

        assert_eq!(
            serde_json::to_value(UserConfirmed { user_id }).ok(),
            Some(serde_json::json!({ "user_id": user_id }))
        );
    }

    #[test]
    fn login_code_requested_payload_has_every_catalog_field() {
        let event = LoginCodeRequested {
            channel: Channel::WhatsApp,
            purpose: LoginCodePurpose::CompanyPurge,
            ..event()
        };

        let value = serde_json::to_value(&event).ok();

        assert_eq!(
            value,
            Some(serde_json::json!({
                "user_id": event.user_id,
                "purpose": "company_purge",
                "channel": "whatsapp",
                "destination": "ana@example.com",
                "code": "987654",
                "expires_at": event.expires_at
            }))
        );
    }

    #[test]
    fn login_code_requested_round_trips_through_json() {
        let event = event();

        let restored = serde_json::to_value(&event)
            .ok()
            .and_then(|value| serde_json::from_value::<LoginCodeRequested>(value).ok());

        assert!(restored == Some(event));
    }
}
