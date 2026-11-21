use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{Email, Phone};
use uuid::Uuid;

use crate::application::ports::user_directory::{Contact, DirectoryUser, UserDirectory};

#[derive(Default)]
pub(crate) struct FakeUserDirectory {
    users: Mutex<Vec<DirectoryUser>>,
}

impl FakeUserDirectory {
    pub(crate) fn add(&self, email: &str, phone: &str, confirmed: bool) -> DirectoryUser {
        let user = DirectoryUser {
            id: Uuid::now_v7(),
            email: Email::new(email).unwrap(),
            phone: Phone::new(phone).unwrap(),
            confirmed,
        };
        self.users.lock().unwrap().push(user.clone());
        user
    }
}

#[async_trait]
impl UserDirectory for FakeUserDirectory {
    async fn find_by_contact(
        &self,
        contact: &Contact,
    ) -> Result<Option<DirectoryUser>, UseCaseError> {
        let users = self.users.lock().unwrap();
        Ok(users
            .iter()
            .find(|user| match contact {
                Contact::Email(email) => &user.email == email,
                Contact::Phone(phone) => &user.phone == phone,
            })
            .cloned())
    }
}
