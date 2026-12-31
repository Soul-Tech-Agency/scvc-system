use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryMember {
    pub phone: String,
    pub owner: bool,
    /// The Brasília day the current membership began.
    pub since: NaiveDate,
}

#[async_trait]
pub trait MembershipDirectory: Send + Sync {
    async fn is_member(&self, company_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError>;

    async fn members(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DirectoryMember>, UseCaseError>;

    async fn user_names(&self, user_ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError>;
}
