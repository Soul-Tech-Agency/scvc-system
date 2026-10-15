use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait ActorDirectory: Send + Sync {
    async fn user_names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError>;

    async fn integration_key_names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError>;
}
