use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::enterprise::entities::assistant_confirmation::{AssistantConfirmation, ItemState};
use crate::enterprise::value_objects::secret::SecretHash;

#[async_trait]
pub trait AssistantConfirmationRepository: Send + Sync {
    async fn register(&self, confirmation: &AssistantConfirmation) -> Result<(), RepositoryError>;

    async fn find_by_token(
        &self,
        token_hash: &SecretHash,
    ) -> Result<Option<AssistantConfirmation>, RepositoryError>;

    async fn start_item(
        &self,
        confirmation_id: Uuid,
        index: i32,
        now: DateTime<Utc>,
    ) -> Result<bool, RepositoryError>;

    async fn finish_item(
        &self,
        confirmation_id: Uuid,
        index: i32,
        state: &ItemState,
        now: DateTime<Utc>,
    ) -> Result<(), RepositoryError>;
}
