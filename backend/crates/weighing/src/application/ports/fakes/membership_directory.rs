use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::membership_directory::MembershipDirectory;

#[derive(Default)]
pub struct FakeMembershipDirectory {
    allowed: HashSet<(Uuid, Uuid, String)>,
    members: HashMap<(Uuid, Uuid), String>,
}

impl FakeMembershipDirectory {
    pub fn allowing(mut self, company_id: Uuid, user_id: Uuid, permission: &str) -> Self {
        self.allowed
            .insert((company_id, user_id, permission.to_string()));
        self
    }

    pub fn named(mut self, company_id: Uuid, user_id: Uuid, name: &str) -> Self {
        self.members.insert((company_id, user_id), name.to_string());
        self
    }
}

#[async_trait]
impl MembershipDirectory for FakeMembershipDirectory {
    async fn allows(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        permission: &str,
    ) -> Result<bool, UseCaseError> {
        Ok(self
            .allowed
            .contains(&(company_id, user_id, permission.to_string())))
    }

    async fn names(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(user_ids
            .iter()
            .filter_map(|id| {
                self.members
                    .get(&(company_id, *id))
                    .map(|name| (*id, name.clone()))
            })
            .collect())
    }
}
