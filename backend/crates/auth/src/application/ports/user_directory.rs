use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{Email, Phone};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Contact {
    Email(Email),
    Phone(Phone),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryUser {
    pub id: Uuid,
    pub email: Email,
    pub phone: Phone,
    pub confirmed: bool,
}

#[async_trait]
pub trait UserDirectory: Send + Sync {
    async fn find_by_contact(
        &self,
        contact: &Contact,
    ) -> Result<Option<DirectoryUser>, UseCaseError>;
}
