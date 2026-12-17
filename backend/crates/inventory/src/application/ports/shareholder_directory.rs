use std::collections::HashSet;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait ShareholderDirectory: Send + Sync {
    async fn shareholder_ids(&self, company_id: Uuid) -> Result<HashSet<Uuid>, UseCaseError>;
}
