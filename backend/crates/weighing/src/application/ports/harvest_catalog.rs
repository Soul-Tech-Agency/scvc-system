use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait HarvestCatalog: Send + Sync {
    async fn exists(&self, company_id: Uuid, harvest_id: Uuid) -> Result<bool, UseCaseError>;

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError>;
}
