use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, TaskStepsResponse, access, found, require, step_state, steps_of};
use crate::application::usecases::labels::Lookups;

pub struct RemoveTaskStepRequest {
    pub task_id: Uuid,
    pub step_id: Uuid,
}

pub struct RemoveTaskStepUseCase {
    lookups: Lookups,
}

impl RemoveTaskStepUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveTaskStepRequest,
    ) -> Result<TaskStepsResponse, UseCaseError> {
        let access = access(&self.lookups, actor, request.task_id).await?;
        require(access.manages)?;
        let repository = &self.lookups.steps;
        let steps = repository
            .of_task(actor.company_id(), request.task_id)
            .await?;
        let (step, place) = found(steps, request.step_id)?;
        let action = ActionPerformed::new(actor, "tasks.task_step.remove", "task_step", step.id())
            .before(step_state(&step, place))
            .personal_fields(PERSONAL_FIELDS);
        repository.remove(&step, action).await?;
        steps_of(&self.lookups, actor, request.task_id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;
    use crate::enterprise::entities::task_step::TaskStep;

    #[tokio::test]
    async fn the_requester_removes_a_step_and_a_responsible_does_not() {
        let world = World::new();
        let area = world.area("Barracão");
        let task = world.task(&area, &[world.joao]);
        let step = TaskStep::new(world.company_id, task.id(), "Medir", world.joao).unwrap();
        world.store.add_step(step.clone());
        let usecase = RemoveTaskStepUseCase::new(world.lookups());
        let request = || RemoveTaskStepRequest {
            task_id: task.id(),
            step_id: step.id(),
        };

        let refused = usecase
            .handle(&world.member(world.joao, &[]), request())
            .await;
        let removed = usecase
            .handle(&world.member(world.ana, &["task:read"]), request())
            .await
            .unwrap();

        assert!(matches!(
            refused,
            Err(UseCaseError::Forbidden("task:update"))
        ));
        assert!(removed.data.is_empty());
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "tasks.task_step.remove");
        assert_eq!(actions[0].before.as_ref().unwrap()["text"], "Medir");
        assert_eq!(actions[0].personal_fields, ["/text"]);
    }
}
