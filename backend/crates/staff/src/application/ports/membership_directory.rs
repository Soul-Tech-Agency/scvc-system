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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryAccount {
    pub user_id: Uuid,
    pub name: String,
}

#[async_trait]
pub trait MembershipDirectory: Send + Sync {
    async fn is_member(&self, company_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError>;

    async fn members(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DirectoryMember>, UseCaseError>;

    /// The confirmed account that proved this phone (E.164), member of a company or not.
    async fn account_with_phone(
        &self,
        phone: &str,
    ) -> Result<Option<DirectoryAccount>, UseCaseError>;

    async fn user_names(&self, user_ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError>;
}
