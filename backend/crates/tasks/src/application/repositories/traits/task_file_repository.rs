use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::task_file::TaskFile;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Added {
    Saved,
    /// The task already has the same bytes in this file, which isn't removed.
    Same(TaskFile),
    /// The task already has `MAX_FILES`.
    Full,
}

#[async_trait]
pub trait TaskFileRepository: Send + Sync {
    /// The files not removed, in the order they were sent.
    async fn of_task(
        &self,
        company_id: Uuid,
        task_id: Uuid,
    ) -> Result<Vec<TaskFile>, RepositoryError>;

    /// Waits for an `add` of the same task still in flight.
    async fn is_saved(
        &self,
        company_id: Uuid,
        task_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError>;

    /// Under the lock of the task's row, the same bytes are looked for before the count.
    async fn add(&self, file: &TaskFile, action: ActionPerformed)
    -> Result<Added, RepositoryError>;

    /// `false` when it was already removed.
    async fn mark_removed(
        &self,
        file: &TaskFile,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError>;
}
