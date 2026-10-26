use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::membership_directory::MembershipDirectory;

#[derive(Default, Clone)]
pub struct FakeMembershipDirectory {
    users: HashMap<Uuid, String>,
    members: HashMap<(Uuid, Uuid), String>,
}

impl FakeMembershipDirectory {
    pub fn user(mut self, user_id: Uuid, name: &str) -> Self {
        self.users.insert(user_id, name.to_string());
        self
    }

    pub fn member(mut self, company_id: Uuid, user_id: Uuid, name: &str, phone: &str) -> Self {
        self.users.insert(user_id, name.to_string());
        self.members
            .insert((company_id, user_id), phone.to_string());
        self
    }
}

#[async_trait]
impl MembershipDirectory for FakeMembershipDirectory {
    async fn is_member(&self, company_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self.members.contains_key(&(company_id, user_id)))
    }

    async fn phones(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(user_ids
            .iter()
            .filter_map(|id| {
                self.members
                    .get(&(company_id, *id))
                    .map(|phone| (*id, phone.clone()))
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
