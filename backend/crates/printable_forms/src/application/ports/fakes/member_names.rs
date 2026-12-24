use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::member_names::MemberNames;

#[derive(Debug, Clone, Default)]
pub struct FakeMemberNames {
    names: HashMap<(Uuid, Uuid), String>,
    failing: bool,
}

impl FakeMemberNames {
    pub fn failing() -> Self {
        Self {
            failing: true,
            ..Self::default()
        }
    }

    pub fn with(mut self, company_id: Uuid, user_id: Uuid, name: &str) -> Self {
        self.names.insert((company_id, user_id), name.to_string());
        self
    }
}

#[async_trait]
impl MemberNames for FakeMemberNames {
    async fn names(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        if self.failing {
            return Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Unexpected("names unavailable".into()),
            ));
        }
        Ok(user_ids
            .iter()
            .filter_map(|id| {
                self.names
                    .get(&(company_id, *id))
                    .map(|name| (*id, name.clone()))
            })
            .collect())
    }
}
