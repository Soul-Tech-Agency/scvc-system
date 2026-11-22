use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait ActorDirectory: Send + Sync {
    async fn names(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
        key_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError>;
}
