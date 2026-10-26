use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait MembershipDirectory: Send + Sync {
    async fn is_member(&self, company_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError>;

    async fn phones(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError>;

    async fn user_names(&self, user_ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError>;
}
