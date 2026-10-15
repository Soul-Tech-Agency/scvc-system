use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{Email, Phone};
use uuid::Uuid;

use crate::application::ports::recipient_directory::{
    MemberRecipient, Recipient, RecipientDirectory,
};

#[derive(Default)]
pub struct FakeRecipientDirectory {
    members: HashMap<Uuid, Vec<MemberRecipient>>,
    users: Vec<Recipient>,
}

pub fn recipient(name: &str, email: &str, phone: &str) -> Recipient {
    Recipient {
        user_id: Uuid::now_v7(),
        name: name.to_string(),
        email: Email::new(email).unwrap(),
        phone: Phone::new(phone).unwrap(),
    }
}

impl FakeRecipientDirectory {
    pub fn with_members(mut self, company_id: Uuid, members: Vec<MemberRecipient>) -> Self {
        self.members.insert(company_id, members);
        self
    }

    pub fn with_users(mut self, users: Vec<Recipient>) -> Self {
        self.users = users;
        self
    }
}

#[async_trait]
impl RecipientDirectory for FakeRecipientDirectory {
    async fn members(&self, company_id: Uuid) -> Result<Vec<MemberRecipient>, UseCaseError> {
        Ok(self.members.get(&company_id).cloned().unwrap_or_default())
    }

    async fn users(&self, ids: &[Uuid]) -> Result<Vec<Recipient>, UseCaseError> {
        Ok(self
            .users
            .iter()
            .filter(|user| ids.contains(&user.user_id))
            .cloned()
            .collect())
    }
}
