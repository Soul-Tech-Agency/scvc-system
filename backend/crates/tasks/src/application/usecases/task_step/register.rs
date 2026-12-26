use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once, record_removed};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, TaskStepsResponse, access, require, step_state, steps_of};
use crate::application::usecases::labels::Lookups;
use crate::enterprise::entities::task_step::{TaskStep, step_limit};

pub struct RegisterTaskStepRequest {
    pub task_id: Uuid,
    pub text: String,
    pub retry: Option<RequestKey>,
}

pub struct RegisterTaskStepResponse {
    pub steps: TaskStepsResponse,
    pub replayed: bool,
}

pub struct RegisterTaskStepUseCase {
    lookups: Lookups,
}

impl RegisterTaskStepUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterTaskStepRequest,
    ) -> Result<RegisterTaskStepResponse, UseCaseError> {
        let access = access(&self.lookups, actor, request.task_id).await?;
        require(access.works)?;
        let attempt = request
            .retry
            .map(|retry| Attempt::new(actor, retry))
            .transpose()?;
        let outcome = once(
            attempt.as_ref(),
            |attempt| self.lookups.steps.saved_by(attempt),
            self.save(
                actor,
                request.task_id,
                &request.text,
                access.user_id,
                attempt.as_ref(),
            ),
        )
        .await?;
        let steps = steps_of(&self.lookups, actor, request.task_id).await?;
        let replayed = match outcome {
            Outcome::Saved(()) => false,
            Outcome::Replayed(id) => {
                if !steps.data.iter().any(|step| step.id() == id) {
                    return Err(record_removed());
                }
                true
            }
        };
        Ok(RegisterTaskStepResponse { steps, replayed })
    }

    async fn save(
        &self,
        actor: &Actor,
        task_id: Uuid,
        text: &str,
        author_id: Uuid,
        attempt: Option<&Attempt>,
    ) -> Result<(), UseCaseError> {
        let company_id = actor.company_id();
        let step = TaskStep::new(company_id, task_id, text, author_id)?;
        let steps = &self.lookups.steps;
        let taken = steps.of_task(company_id, task_id).await?.len();
        let action =
            ActionPerformed::new(actor, "tasks.task_step.register", "task_step", step.id())
                .after(step_state(&step, taken + 1))
                .personal_fields(PERSONAL_FIELDS);
        if !steps.add(&step, action, attempt).await? {
            return Err(step_limit().into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::World;
    use crate::enterprise::entities::task_step::MAX_STEPS;

    fn request(task_id: Uuid) -> RegisterTaskStepRequest {
        RegisterTaskStepRequest {
            task_id,
            text: " Pedir cotação ".to_string(),
            retry: None,
        }
    }

    #[tokio::test]
    async fn ac25_a_responsible_adds_a_step_last_and_it_is_audited() {
        let world = World::new();
        let area = world.area("Barracão");
        let task = world.task(&area, &[world.joao]);
        let first = TaskStep::new(world.company_id, task.id(), "Medir", world.ana).unwrap();
        world.store.add_step(first);

        let response = RegisterTaskStepUseCase::new(world.lookups())
            .handle(&world.member(world.joao, &[]), request(task.id()))
            .await
            .unwrap();

        let texts: Vec<&str> = response.steps.data.iter().map(TaskStep::text).collect();
        assert_eq!(texts, ["Medir", "Pedir cotação"]);
        let actions = world.store.actions();
        assert_eq!(actions[0].action, "tasks.task_step.register");
        assert_eq!(actions[0].after.as_ref().unwrap()["position"], 2);
        assert_eq!(actions[0].personal_fields, ["/text"]);
    }

    #[tokio::test]
    async fn who_only_reads_the_task_adds_nothing() {
        let world = World::new();
        let area = world.area("Barracão");
        let task = world.task(&area, &[world.joao]);

        let result = RegisterTaskStepUseCase::new(world.lookups())
            .handle(
                &world.member(world.pedro, &["task:read"]),
                request(task.id()),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("task:update"))
        ));
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_task_takes_at_most_50_steps() {
        let world = World::new();
        let area = world.area("Barracão");
        let task = world.task(&area, &[world.joao]);
        for _ in 0..MAX_STEPS {
            let step = TaskStep::new(world.company_id, task.id(), "Medir", world.ana).unwrap();
            world.store.add_step(step);
        }

        let result = RegisterTaskStepUseCase::new(world.lookups())
            .handle(&world.owner(), request(task.id()))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "task_step_limit",
                ..
            }))
        ));
        assert!(world.store.actions().is_empty());
    }
}
