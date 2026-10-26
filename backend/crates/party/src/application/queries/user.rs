use shared_kernel::value_objects::{Email, Phone};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSummary {
    pub id: Uuid,
    pub email: Option<Email>,
    pub phone: Phone,
    pub confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserContact {
    pub user_id: Uuid,
    pub name: String,
    pub email: Option<Email>,
    pub phone: Phone,
}
