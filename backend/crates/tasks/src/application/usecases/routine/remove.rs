use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{active_routine, labels_of, routine_state};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::enterprise::entities::routine::Routine;

pub struct RemoveRoutineRequest {
    pub id: Uuid,
}

pub struct RemoveRoutineResponse {
    pub data: Routine,
    pub labels: Labels,
}

pub struct RemoveRoutineUseCase {
    lookups: Lookups,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl RemoveRoutineUseCase {
    pub fn new(lookups: Lookups, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
        Self {
            lookups,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveRoutineRequest,
    ) -> Result<RemoveRoutineResponse, UseCaseError> {
        actor.require("routine:delete")?;

        let before = active_routine(&self.lookups, actor.company_id(), request.id).await?;
        let mut routine = before.clone();
        routine.remove(shared_kernel::now());

        let action = ActionPerformed::new(actor, "tasks.routine.remove", "routine", routine.id())
            .before(routine_state(&before))
            .after(routine_state(&routine));
        self.unit_of_work
            .commit(Changes {
                routines: vec![Stored::Changed(routine.clone())],
                actions: vec![action],
                ..Changes::default()
            })
            .await?;

        let labels = labels_of(&self.lookups, actor, std::slice::from_ref(&routine)).await?;
        Ok(RemoveRoutineResponse {
            data: routine,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;

    use super::*;
    use crate::application::usecases::fixtures::World;
    use crate::application::usecases::routine_run::create_due::{
        CreateRoutineRunsRequest, CreateRoutineRunsUseCase,
    };
    use crate::enterprise::value_objects::brasilia::today;
    use crate::enterprise::value_objects::person_ref::PersonRef;

    fn usecase(world: &World) -> RemoveRoutineUseCase {
        RemoveRoutineUseCase::new(world.lookups(), world.store.clone())
    }

    #[tokio::test]
    async fn a_removed_routine_makes_no_more_runs_and_keeps_the_ones_already_made() {
        let world = World::new();
        let area = world.area("Animais");
        let joao = [PersonRef::Member(world.joao)];
        let with_run = world.routine(&area, &joao, &[]);
        let run = world.run(&with_run, today());
        let without_run = world.routine(&area, &joao, &[]);

        for routine in [&with_run, &without_run] {
            let response = usecase(&world)
                .handle(
                    &world.member(world.ana, &["routine:delete"]),
                    RemoveRoutineRequest { id: routine.id() },
                )
                .await
                .unwrap();
            assert!(response.data.is_removed());
        }
        CreateRoutineRunsUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
        )
        .handle(&Caller::system(None), CreateRoutineRunsRequest)
        .await
        .unwrap();

        assert_eq!(world.store.runs(), [run]);
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "tasks.routine.remove");
        assert!(action.before.as_ref().unwrap()["deleted_at"].is_null());
        assert!(action.after.as_ref().unwrap()["deleted_at"].is_string());
    }

    #[tokio::test]
    async fn needs_the_permission_and_a_routine_not_removed_of_the_company() {
        let world = World::new();
        let area = world.area("Animais");
        let joao = [PersonRef::Member(world.joao)];
        let routine = world.routine(&area, &joao, &[]);
        let removed = world.removed_routine(&area, &joao);

        let refused = usecase(&world)
            .handle(
                &world.member(world.joao, &["routine:update"]),
                RemoveRoutineRequest { id: routine.id() },
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Forbidden("routine:delete"))
        ));
        for (actor, id) in [
            (world.stranger(), routine.id()),
            (world.owner(), removed.id()),
        ] {
            assert!(matches!(
                usecase(&world)
                    .handle(&actor, RemoveRoutineRequest { id })
                    .await,
                Err(UseCaseError::NotFound("routine"))
            ));
        }
        assert!(!world.store.routine(routine.id()).unwrap().is_removed());
    }
}
