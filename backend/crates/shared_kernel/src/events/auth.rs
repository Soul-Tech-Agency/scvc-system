use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::events::Event;
use crate::value_objects::{Channel, LoginCodePurpose};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserConfirmed {
    pub user_id: Uuid,
    #[serde(default)]
    pub channel: Option<Channel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactChangeConfirmed {
    pub user_id: Uuid,
    pub channel: Channel,
    pub destination: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanyPurgeConfirmed {
    pub purge_request_id: Uuid,
    pub user_id: Uuid,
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

impl fmt::Debug for LoginCodeRequested {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LoginCodeRequested")
            .field("user_id", &self.user_id)
            .field("purpose", &self.purpose)
            .field("channel", &self.channel)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

impl Event for LoginCodeRequested {
    const TYPE: &'static str = "LoginCodeRequested";
    const SENSITIVE: bool = true;
}

impl_event!(UserConfirmed, ContactChangeConfirmed, CompanyPurgeConfirmed);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::Caller;
    use crate::events::{EventEnvelope, assert_round_trip};

    fn login_code_requested() -> LoginCodeRequested {
        LoginCodeRequested {
            user_id: Uuid::now_v7(),
            purpose: LoginCodePurpose::SignUp,
            channel: Channel::WhatsApp,
            destination: "+5514999999999".to_string(),
            code: "482913".to_string(),
            expires_at: Utc::now(),
        }
    }

    #[test]
    fn every_auth_event_round_trips_through_an_envelope() {
        assert_round_trip(UserConfirmed {
            user_id: Uuid::now_v7(),
            channel: Some(Channel::Email),
        });
        assert_round_trip(ContactChangeConfirmed {
            user_id: Uuid::now_v7(),
            channel: Channel::WhatsApp,
            destination: "+5514999999999".to_string(),
        });
        assert_round_trip(CompanyPurgeConfirmed {
            purge_request_id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
        });
        assert_round_trip(login_code_requested());
    }

    #[test]
    fn only_login_code_requested_is_sensitive() {
        let origin = Caller::system(None);
        let user_id = Uuid::now_v7();

        assert!(EventEnvelope::new(&origin, &login_code_requested()).sensitive);
        assert!(
            !EventEnvelope::new(
                &origin,
                &UserConfirmed {
                    user_id,
                    channel: None
                }
            )
            .sensitive
        );
        assert!(
            !EventEnvelope::new(
                &origin,
                &ContactChangeConfirmed {
                    user_id,
                    channel: Channel::Email,
                    destination: "maria@example.com".to_string(),
                }
            )
            .sensitive
        );
        assert!(
            !EventEnvelope::new(
                &origin,
                &CompanyPurgeConfirmed {
                    purge_request_id: Uuid::now_v7(),
                    user_id,
                }
            )
            .sensitive
        );
    }

    #[test]
    fn a_user_confirmed_stored_without_the_channel_still_decodes() {
        let user_id = Uuid::now_v7();
        let payload: UserConfirmed =
            serde_json::from_value(serde_json::json!({ "user_id": user_id })).unwrap();

        assert_eq!(
            payload,
            UserConfirmed {
                user_id,
                channel: None
            }
        );
    }

    #[test]
    fn login_code_requested_debug_hides_the_code_and_destination() {
        let debug = format!("{:?}", login_code_requested());

        assert!(!debug.contains("482913"));
        assert!(!debug.contains("+5514999999999"));
    }
}
