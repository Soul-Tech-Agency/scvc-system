use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{Email, Phone};
use uuid::Uuid;

use crate::application::ports::recipient_directory::{
    MemberRecipient, RecipientDirectory, UserRecipient,
};

#[derive(Clone)]
pub(crate) struct Person {
    pub(crate) user_id: Uuid,
    pub(crate) name: String,
    pub(crate) email: &'static str,
    pub(crate) phone: &'static str,
    pub(crate) owner: bool,
}

impl Person {
    pub(crate) fn new(email: &'static str, phone: &'static str) -> Self {
        Self {
            user_id: Uuid::now_v7(),
            name: "Ana Souza".into(),
            email,
            phone,
            owner: false,
        }
    }
}

#[derive(Default)]
pub(crate) struct FakeRecipients {
    members: Mutex<HashMap<Uuid, Vec<Person>>>,
}

impl FakeRecipients {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn add_member(&self, company_id: Uuid, person: Person) {
        self.members
            .lock()
            .unwrap()
            .entry(company_id)
            .or_default()
            .push(person);
    }
}

#[async_trait]
impl RecipientDirectory for FakeRecipients {
    async fn members(&self, company_id: Uuid) -> Result<Vec<MemberRecipient>, UseCaseError> {
        let members = self.members.lock().unwrap();
        Ok(members
            .get(&company_id)
            .into_iter()
            .flatten()
            .map(|p| MemberRecipient {
                user_id: p.user_id,
                name: p.name.clone(),
                email: Email::new(p.email).unwrap(),
                phone: Phone::new(p.phone).unwrap(),
                owner: p.owner,
            })
            .collect())
    }

    async fn users(&self, ids: &[Uuid]) -> Result<Vec<UserRecipient>, UseCaseError> {
        let members = self.members.lock().unwrap();
        let mut users: Vec<UserRecipient> = Vec::new();
        for p in members.values().flatten() {
            if ids.contains(&p.user_id) && !users.iter().any(|u| u.user_id == p.user_id) {
                users.push(UserRecipient {
                    user_id: p.user_id,
                    name: p.name.clone(),
                    email: Email::new(p.email).unwrap(),
                    phone: Phone::new(p.phone).unwrap(),
                });
            }
        }
        Ok(users)
    }
}
