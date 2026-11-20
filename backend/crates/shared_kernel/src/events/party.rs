use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Event;
use crate::value_objects::Channel;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserRegistered {
    pub user_id: Uuid,
    pub email: String,
    pub phone: String,
    pub confirmation_channel: Channel,
}

impl Event for UserRegistered {
    const TYPE: &'static str = "UserRegistered";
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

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
}
