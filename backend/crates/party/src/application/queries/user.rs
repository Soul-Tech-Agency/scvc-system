use shared_kernel::value_objects::{Channel, Email, Phone};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSummary {
    pub id: Uuid,
    pub email: Option<Email>,
    pub email_proven: bool,
    pub phone: Phone,
    pub phone_proven: bool,
    pub confirmed: bool,
    pub confirmation_channel: Option<Channel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserContact {
    pub user_id: Uuid,
    pub name: String,
    pub email: Option<Email>,
    pub email_proven: bool,
    pub phone: Phone,
    pub phone_proven: bool,
}
