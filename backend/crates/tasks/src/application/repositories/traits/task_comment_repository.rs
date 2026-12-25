use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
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

    async fn add(
        &self,
        comment: &TaskComment,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError>;

    /// `Conflict` when the comment changed since it was read.
    async fn update(
        &self,
        comment: &TaskComment,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
