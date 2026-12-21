use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait SaleDirectory: Send + Sync {
    async fn titles_by_movement(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, UseCaseError>;
}
