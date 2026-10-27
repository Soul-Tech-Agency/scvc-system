use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{Channel, Email, Phone};
use uuid::Uuid;

use crate::enterprise::value_objects::contact::Contact;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryUser {
    pub id: Uuid,
    pub email: Option<Email>,
    pub email_proven: bool,
    pub phone: Phone,
    pub phone_proven: bool,
    pub confirmed: bool,
    pub confirmation_channel: Option<Channel>,
}

impl DirectoryUser {
    pub fn logs_in_with(&self, contact: &Contact) -> bool {
        match (self.confirmed, contact) {
            (true, Contact::Email(_)) => self.email_proven,
            (true, Contact::Phone(_)) => self.phone_proven,
            (false, contact) => self
                .confirmation_channel
                .is_none_or(|channel| channel == contact.channel()),
        }
    }
}

#[async_trait]
pub trait UserDirectory: Send + Sync {
    async fn find_by_contact(
        &self,
        contact: &Contact,
    ) -> Result<Option<DirectoryUser>, UseCaseError>;
}
