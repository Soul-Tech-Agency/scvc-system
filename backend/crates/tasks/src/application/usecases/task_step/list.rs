use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TaskStepsResponse, access, steps_of};
use crate::application::usecases::labels::Lookups;

pub struct ListTaskStepsRequest {
    pub task_id: Uuid,
}

pub struct ListTaskStepsUseCase {
    lookups: Lookups,
}

impl ListTaskStepsUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListTaskStepsRequest,
    ) -> Result<TaskStepsResponse, UseCaseError> {
        access(&self.lookups, actor, request.task_id).await?;
        steps_of(&self.lookups, actor, request.task_id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, integration};
    use crate::enterprise::entities::task_step::TaskStep;

    #[tokio::test]
    async fn only_a_person_who_can_open_the_task_reads_its_steps_with_who_did_them() {
        let world = World::new();
        let area = world.area("Barracão");
        let task = world.task(&area, &[world.joao]);
        let task_id = task.id();
        let mut step =
            TaskStep::new(world.company_id, task.id(), "Medir o vão", world.joao).unwrap();
        step.mark(true, world.joao);
        world.store.add_step(step);
        let usecase = ListTaskStepsUseCase::new(world.lookups());
        let read = |actor: Actor| {
            let usecase = &usecase;
            async move {
                usecase
                    .handle(&actor, ListTaskStepsRequest { task_id })
                    .await
            }
        };

        for actor in [
            world.owner(),
            world.member(world.joao, &[]),
            world.member(world.pedro, &["task:read"]),
        ] {
            let response = read(actor).await.unwrap();
            assert_eq!(response.data.len(), 1);
            let by = response.data[0].done().unwrap().by;
            assert_eq!(response.labels.person(by).name.as_deref(), Some("João"));
        }
        assert!(matches!(
            read(world.member(world.pedro, &[])).await,
            Err(UseCaseError::Forbidden("task:read"))
        ));
        assert!(matches!(
            read(world.stranger()).await,
            Err(UseCaseError::NotFound("task"))
        ));
        assert!(
            read(integration(world.company_id, &["task:read", "task:update"]))
                .await
                .is_err()
        );
    }
}
