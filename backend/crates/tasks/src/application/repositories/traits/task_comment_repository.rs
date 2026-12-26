use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Stored};
use uuid::Uuid;

use crate::enterprise::entities::task_comment::TaskComment;

#[async_trait]
pub trait TaskCommentRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        task_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TaskComment>, RepositoryError>;

    /// The comment a retry's key already saved.
    async fn saved_by(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError>;

    async fn add(
        &self,
        comment: &TaskComment,
        action: ActionPerformed,
        attempt: Option<&Attempt>,
    ) -> Result<(), RepositoryError>;

    /// `Conflict` when the comment changed since it was read.
    async fn update(
        &self,
        comment: &TaskComment,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
