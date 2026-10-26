use async_trait::async_trait;
use shared_kernel::UseCaseError;

use crate::application::ports::user_directory::{DirectoryUser, UserDirectory};
use crate::enterprise::value_objects::contact::Contact;

#[derive(Default)]
pub struct FakeUserDirectory {
    users: Vec<DirectoryUser>,
}

impl FakeUserDirectory {
    pub fn with(users: Vec<DirectoryUser>) -> Self {
        Self { users }
    }
}

#[async_trait]
impl UserDirectory for FakeUserDirectory {
    async fn find_by_contact(
        &self,
        contact: &Contact,
    ) -> Result<Option<DirectoryUser>, UseCaseError> {
        Ok(self
            .users
            .iter()
            .find(|user| match contact {
                Contact::Email(email) => user.email.as_ref() == Some(email),
                Contact::Phone(phone) => &user.phone == phone,
            })
            .cloned())
    }
}
