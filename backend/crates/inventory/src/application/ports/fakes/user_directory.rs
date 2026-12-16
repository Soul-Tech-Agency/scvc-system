use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::user_directory::UserDirectory;

#[derive(Default)]
pub struct FakeUserDirectory {
    users: HashMap<(Uuid, Uuid), String>,
}

impl FakeUserDirectory {
    pub fn with(mut self, company_id: Uuid, user_id: Uuid, name: &str) -> Self {
        self.users.insert((company_id, user_id), name.to_string());
        self
    }
}

#[async_trait]
impl UserDirectory for FakeUserDirectory {
    async fn names(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(user_ids
            .iter()
            .filter_map(|id| {
                self.users
                    .get(&(company_id, *id))
                    .map(|name| (*id, name.clone()))
            })
            .collect())
    }
}
