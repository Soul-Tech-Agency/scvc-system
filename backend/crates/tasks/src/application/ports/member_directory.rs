use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Person {
    pub name: Option<String>,
    pub member: bool,
}

#[async_trait]
pub trait MemberDirectory: Send + Sync {
    async fn members(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, UseCaseError>;

    async fn all(&self, company_id: Uuid) -> Result<Vec<(Uuid, String)>, UseCaseError>;

    async fn people(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Person>, UseCaseError>;
}
