use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::member_directory::MemberDirectory;

#[derive(Default)]
pub struct FakeMemberDirectory {
    names: Vec<(Uuid, Uuid, String)>,
}

impl FakeMemberDirectory {
    pub fn with(mut self, company_id: Uuid, user_id: Uuid, name: &str) -> Self {
        self.names.push((company_id, user_id, name.to_string()));
        self
    }
}

#[async_trait]
impl MemberDirectory for FakeMemberDirectory {
    async fn names(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(self
            .names
            .iter()
            .filter(|(company, user, _)| *company == company_id && user_ids.contains(user))
            .map(|(_, user, name)| (*user, name.clone()))
            .collect())
    }
}
