use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{Email, Phone};
use uuid::Uuid;

use crate::enterprise::value_objects::contact::Contact;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryUser {
    pub id: Uuid,
    pub email: Option<Email>,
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
