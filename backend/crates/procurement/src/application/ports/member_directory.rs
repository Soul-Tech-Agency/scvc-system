use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait MemberDirectory: Send + Sync {
    async fn names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError>;

    async fn approvers(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError>;
}
