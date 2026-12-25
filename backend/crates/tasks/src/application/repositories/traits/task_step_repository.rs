use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::task_step::TaskStep;

#[async_trait]
pub trait TaskStepRepository: Send + Sync {
    /// In the order of the task.
    async fn of_task(
        &self,
        company_id: Uuid,
        task_id: Uuid,
    ) -> Result<Vec<TaskStep>, RepositoryError>;

    /// Adds it last; `false` when the task already has the most steps it can.
    async fn add(&self, step: &TaskStep, action: ActionPerformed) -> Result<bool, RepositoryError>;

    /// `Conflict` when the step changed since it was read; `place` is 1-based.
    async fn update(
        &self,
        step: &TaskStep,
        place: Option<usize>,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError>;

    /// `Conflict` when the step changed since it was read.
    async fn remove(&self, step: &TaskStep, action: ActionPerformed)
    -> Result<(), RepositoryError>;
}
