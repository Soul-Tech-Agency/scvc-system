use std::collections::HashSet;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// Which records show a person's pay (#158). Asked only for a reader who may not see it.
#[async_trait]
pub trait PayDirectory: Send + Sync {
    /// Of `ids`, those that show a person's pay in this company; and, of `bills`, which name a
    /// bill or its settlement, those that no longer exist, since nobody can tell what they were.
    async fn pay_among(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        bills: &[Uuid],
    ) -> Result<HashSet<Uuid>, UseCaseError>;
}
