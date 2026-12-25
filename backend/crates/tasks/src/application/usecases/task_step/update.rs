use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, TaskStepsResponse, access, found, require, step_state, steps_of};
use crate::application::usecases::labels::Lookups;

pub struct UpdateTaskStepRequest {
    pub task_id: Uuid,
    pub step_id: Uuid,
    pub text: Option<String>,
    pub position: Option<i32>,
    pub done: Option<bool>,
}

pub struct UpdateTaskStepUseCase {
    lookups: Lookups,
}

fn place_of(position: i32, last: usize) -> Result<usize, DomainError> {
    usize::try_from(position)
        .ok()
        .filter(|place| *place > 0)
        .map(|place| place.min(last))
        .ok_or_else(|| DomainError::Invalid {
            field: "position",
            message: "Informe a posição do passo a partir de 1.".to_string(),
        })
}

impl UpdateTaskStepUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateTaskStepRequest,
    ) -> Result<TaskStepsResponse, UseCaseError> {
        let access = access(&self.lookups, actor, request.task_id).await?;
        if request.text.is_some() || request.position.is_some() {
            require(access.manages)?;
        }
        if request.done.is_some() {
            require(access.works)?;
        }
        let repository = &self.lookups.steps;
        let steps = repository
            .of_task(actor.company_id(), request.task_id)
            .await?;
        let last = steps.len();
        let (mut step, place) = found(steps, request.step_id)?;
        let before = step_state(&step, place);
        if let Some(text) = &request.text {
            step.rename(text)?;
        }
        if let Some(done) = request.done {
            step.mark(done, access.user_id);
        }
        let wanted = match request.position {
            Some(position) => place_of(position, last)?,
            None => place,
        };
        let after = step_state(&step, wanted);
        if before != after {
            let action =
                ActionPerformed::new(actor, "tasks.task_step.update", "task_step", step.id())
                    .before(before)
                    .after(after)
                    .personal_fields(PERSONAL_FIELDS);
            repository
                .update(&step, (wanted != place).then_some(wanted), action)
                .await?;
        }
        steps_of(&self.lookups, actor, request.task_id).await
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::AssistantReach;

    use super::*;
    use crate::application::usecases::fixtures::{World, granted};
    use crate::enterprise::entities::task::Task;
    use crate::enterprise::entities::task_step::TaskStep;

    struct Case {
        world: World,
        task: Task,
        steps: Vec<Uuid>,
    }

    fn case() -> Case {
        let world = World::new();
        let area = world.area("Barracão");
        let task = world.task(&area, &[world.joao]);
        let steps = ["Medir", "Cotar", "Comprar"]
            .map(|text| {
                let step = TaskStep::new(world.company_id, task.id(), text, world.ana).unwrap();
                let id = step.id();
                world.store.add_step(step);
                id
            })
            .to_vec();
        Case { world, task, steps }
    }

    impl Case {
        fn request(&self, step: usize) -> UpdateTaskStepRequest {
            UpdateTaskStepRequest {
                task_id: self.task.id(),
                step_id: self.steps[step],
                text: None,
                position: None,
                done: None,
            }
        }

        async fn update(
            &self,
            actor: &Actor,
            request: UpdateTaskStepRequest,
        ) -> Result<Vec<String>, UseCaseError> {
            UpdateTaskStepUseCase::new(self.world.lookups())
                .handle(actor, request)
                .await
                .map(|response| {
                    response
                        .data
                        .iter()
                        .map(|step| step.text().to_string())
                        .collect()
                })
        }
    }

    #[tokio::test]
    async fn a_responsible_ticks_a_step_but_does_not_rename_or_move_it() {
        let case = case();
        let joao = case.world.member(case.world.joao, &[]);
        let done = UpdateTaskStepRequest {
            done: Some(true),
            ..case.request(1)
        };
        let renamed = UpdateTaskStepRequest {
            text: Some("Outro".to_string()),
            done: Some(true),
            ..case.request(0)
        };
        let moved = UpdateTaskStepRequest {
            position: Some(1),
            ..case.request(2)
        };

        case.update(&joao, done).await.unwrap();

        for request in [renamed, moved] {
            assert!(matches!(
                case.update(&joao, request).await,
                Err(UseCaseError::Forbidden("task:update"))
            ));
        }
        let steps = case.world.store.steps();
        assert_eq!(steps[1].done().unwrap().by, case.world.joao);
        assert_eq!(steps[0].done(), None);
        assert_eq!(case.world.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn the_requester_who_can_open_the_task_renames_and_moves_but_does_not_tick() {
        let case = case();
        let ana = case.world.member(case.world.ana, &["task:read"]);
        let change = UpdateTaskStepRequest {
            text: Some("Comprar na loja".to_string()),
            position: Some(1),
            ..case.request(2)
        };
        let done = UpdateTaskStepRequest {
            done: Some(true),
            ..case.request(0)
        };

        assert_eq!(
            case.update(&ana, change).await.unwrap(),
            ["Comprar na loja", "Medir", "Cotar"]
        );
        assert!(matches!(
            case.update(&ana, done).await,
            Err(UseCaseError::Forbidden("task:update"))
        ));
        assert!(matches!(
            case.update(
                &case.world.member(case.world.ana, &[]),
                UpdateTaskStepRequest {
                    position: Some(1),
                    ..case.request(0)
                }
            )
            .await,
            Err(UseCaseError::Forbidden("task:read"))
        ));
    }

    #[tokio::test]
    async fn a_change_that_changes_nothing_writes_nothing_and_a_bad_position_is_refused() {
        let case = case();
        let owner = case.world.owner();
        let same = UpdateTaskStepRequest {
            text: Some("Medir".to_string()),
            position: Some(1),
            done: Some(false),
            ..case.request(0)
        };
        let bad = UpdateTaskStepRequest {
            position: Some(0),
            ..case.request(0)
        };

        case.update(&owner, same).await.unwrap();

        assert!(matches!(
            case.update(&owner, bad).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "position",
                ..
            }))
        ));
        assert!(case.world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn through_the_assistant_the_own_rights_also_need_the_scope() {
        let case = case();
        let through = |user_id: Uuid, scope: &[&str]| {
            Actor::assistant(
                None,
                user_id,
                case.world.company_id,
                false,
                granted(&["task:read"]),
                AssistantReach::Only(granted(scope)),
                Uuid::now_v7(),
            )
        };
        let done = || UpdateTaskStepRequest {
            done: Some(true),
            ..case.request(0)
        };
        let moved = || UpdateTaskStepRequest {
            position: Some(1),
            ..case.request(2)
        };
        let (joao, ana) = (case.world.joao, case.world.ana);

        for (user_id, request) in [(joao, done()), (ana, moved())] {
            assert!(matches!(
                case.update(&through(user_id, &["task:read"]), request)
                    .await,
                Err(UseCaseError::Forbidden("task:update"))
            ));
        }
        for (user_id, request) in [(joao, done()), (ana, moved())] {
            case.update(&through(user_id, &["task:read", "task:update"]), request)
                .await
                .unwrap();
        }
    }

    #[tokio::test]
    async fn a_step_of_another_task_is_not_found() {
        let case = case();
        let area = case.world.area("Pátio");
        let other = case.world.task(&area, &[case.world.joao]);
        let request = UpdateTaskStepRequest {
            task_id: other.id(),
            done: Some(true),
            ..case.request(0)
        };

        assert!(matches!(
            case.update(&case.world.owner(), request).await,
            Err(UseCaseError::NotFound("step"))
        ));
    }
}
