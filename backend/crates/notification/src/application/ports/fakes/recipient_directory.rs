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
    owners: HashMap<Uuid, Vec<Recipient>>,
    users: Vec<Recipient>,
    company_names: HashMap<Uuid, String>,
}

pub fn recipient(name: &str, email: &str, phone: &str) -> Recipient {
    Recipient {
        user_id: Uuid::now_v7(),
        name: name.to_string(),
        email: Some(Email::new(email).unwrap()),
        email_proven: true,
        phone: Phone::new(phone).unwrap(),
        phone_proven: true,
    }
}

impl FakeRecipientDirectory {
    pub fn with_members(mut self, company_id: Uuid, members: Vec<MemberRecipient>) -> Self {
        self.members.insert(company_id, members);
        self
    }

    pub fn with_owners(mut self, company_id: Uuid, owners: Vec<Recipient>) -> Self {
        self.owners.insert(company_id, owners);
        self
    }

    pub fn with_users(mut self, users: Vec<Recipient>) -> Self {
        self.users = users;
        self
    }

    pub fn with_company_name(mut self, company_id: Uuid, name: &str) -> Self {
        self.company_names.insert(company_id, name.to_string());
        self
    }
}

#[async_trait]
impl RecipientDirectory for FakeRecipientDirectory {
    async fn members(&self, company_id: Uuid) -> Result<Vec<MemberRecipient>, UseCaseError> {
        Ok(self.members.get(&company_id).cloned().unwrap_or_default())
    }

    async fn owners(&self, company_id: Uuid) -> Result<Vec<Recipient>, UseCaseError> {
        if let Some(owners) = self.owners.get(&company_id) {
            return Ok(owners.clone());
        }
        Ok(self
            .members
            .get(&company_id)
            .into_iter()
            .flatten()
            .filter(|member| member.owner)
            .map(|member| member.recipient.clone())
            .collect())
    }

    async fn users(&self, ids: &[Uuid]) -> Result<Vec<Recipient>, UseCaseError> {
        Ok(self
            .users
            .iter()
            .filter(|user| ids.contains(&user.user_id))
            .cloned()
            .collect())
    }

    async fn company_name(&self, company_id: Uuid) -> Result<Option<String>, UseCaseError> {
        Ok(self.company_names.get(&company_id).cloned())
    }
}
