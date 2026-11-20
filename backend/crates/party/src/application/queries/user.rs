use shared_kernel::RepositoryError;
use shared_kernel::value_objects::{Email, Phone};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Contact {
    Email(Email),
    Phone(Phone),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSummary {
    pub id: Uuid,
    pub email: Email,
    pub phone: Phone,
    pub confirmed: bool,
}

pub async fn find_user_by_contact(
    _pool: &PgPool,
    _contact: &Contact,
) -> Result<Option<UserSummary>, RepositoryError> {
    todo!()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserContact {
    pub user_id: Uuid,
    pub name: String,
    pub email: Email,
    pub phone: Phone,
}

pub async fn find_user_contacts(
    _pool: &PgPool,
    _ids: &[Uuid],
) -> Result<Vec<UserContact>, RepositoryError> {
    todo!()
}
