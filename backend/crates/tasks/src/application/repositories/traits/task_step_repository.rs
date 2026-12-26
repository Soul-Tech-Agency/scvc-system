use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Stored};
use uuid::Uuid;

use crate::enterprise::entities::task_step::{StepMove, TaskStep};

/// The audit's record with the places read inside the write.
pub fn placed(
    mut action: ActionPerformed,
    before: Option<usize>,
    after: Option<usize>,
) -> ActionPerformed {
    for (state, place) in [(&mut action.before, before), (&mut action.after, after)] {
        if let (Some(state), Some(place)) = (state, place) {
            state["position"] = place.into();
        }
    }
    action
}

#[async_trait]
pub trait TaskStepRepository: Send + Sync {
    /// In the order of the task.
    async fn of_task(
        &self,
        company_id: Uuid,
        task_id: Uuid,
    ) -> Result<Vec<TaskStep>, RepositoryError>;

    /// What an earlier request with this key saved.
    async fn saved_by(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError>;

    /// Adds it last; `false`, keeping no key, when the task already has the most steps it can.
    async fn add(
        &self,
        step: &TaskStep,
        action: ActionPerformed,
        attempt: Option<&Attempt>,
    ) -> Result<bool, RepositoryError>;

    /// `Conflict` when the step changed since it was read, or when the order isn't the one the
    /// move was asked on.
    async fn update(
        &self,
        step: &TaskStep,
        step_move: Option<StepMove>,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError>;

    /// `Conflict` when the step changed since it was read.
    async fn remove(&self, step: &TaskStep, action: ActionPerformed)
    -> Result<(), RepositoryError>;
}
