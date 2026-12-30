use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::membership_directory::{
    DirectoryAccount, DirectoryMember, MembershipDirectory,
};

#[derive(Default, Clone)]
pub struct FakeMembershipDirectory {
    users: HashMap<Uuid, String>,
    members: HashMap<(Uuid, Uuid), DirectoryMember>,
    phones: Arc<Mutex<HashMap<String, DirectoryAccount>>>,
}

impl FakeMembershipDirectory {
    pub fn sign_up(&self, phone: &str, user_id: Uuid, name: &str) {
        self.phones.lock().unwrap().insert(
            phone.to_string(),
            DirectoryAccount {
                user_id,
                name: name.to_string(),
            },
        );
    }

    pub fn user(mut self, user_id: Uuid, name: &str) -> Self {
        self.users.insert(user_id, name.to_string());
        self
    }

    pub fn member(mut self, company_id: Uuid, user_id: Uuid, name: &str, phone: &str) -> Self {
        self.users.insert(user_id, name.to_string());
        self.members.insert(
            (company_id, user_id),
            DirectoryMember {
                phone: phone.to_string(),
                owner: false,
                since: NaiveDate::from_ymd_opt(2026, 1, 2).unwrap(),
            },
        );
        self
    }

    pub fn owner_since(mut self, company_id: Uuid, user_id: Uuid, since: NaiveDate) -> Self {
        let member = self.members.get_mut(&(company_id, user_id)).unwrap();
        member.owner = true;
        member.since = since;
        self
    }
}

#[async_trait]
impl MembershipDirectory for FakeMembershipDirectory {
    async fn is_member(&self, company_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self.members.contains_key(&(company_id, user_id)))
    }

    async fn members(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DirectoryMember>, UseCaseError> {
        Ok(user_ids
            .iter()
            .filter_map(|id| {
                self.members
                    .get(&(company_id, *id))
                    .map(|member| (*id, member.clone()))
            })
            .collect())
    }

    async fn account_with_phone(
        &self,
        phone: &str,
    ) -> Result<Option<DirectoryAccount>, UseCaseError> {
        Ok(self.phones.lock().unwrap().get(phone).cloned())
    }

    async fn user_names(&self, user_ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(user_ids
            .iter()
            .filter_map(|id| self.users.get(id).map(|name| (*id, name.clone())))
            .collect())
    }
}
