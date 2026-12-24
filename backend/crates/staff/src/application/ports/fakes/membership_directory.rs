use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::membership_directory::{DirectoryMember, MembershipDirectory};

#[derive(Default, Clone)]
pub struct FakeMembershipDirectory {
    users: HashMap<Uuid, String>,
    members: HashMap<(Uuid, Uuid), DirectoryMember>,
}

impl FakeMembershipDirectory {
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

    async fn user_names(&self, user_ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(user_ids
            .iter()
            .filter_map(|id| self.users.get(id).map(|name| (*id, name.clone())))
            .collect())
    }
}
