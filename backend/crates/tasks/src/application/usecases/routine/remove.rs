use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{active_routine, labels_of, routine_state};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::routine_run::missing_runs;
use crate::enterprise::entities::routine::{Routine, first_day};
use crate::enterprise::value_objects::brasilia::today;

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

        let company_id = actor.company_id();
        let before = active_routine(&self.lookups, company_id, request.id).await?;
        let mut routine = before.clone();
        routine.remove(shared_kernel::now());

        let today = today();
        let made = self.lookups.runs.made(company_id, first_day(today)).await?;
        let action = ActionPerformed::new(actor, "tasks.routine.remove", "routine", routine.id())
            .before(routine_state(&before))
            .after(routine_state(&routine));
        self.unit_of_work
            .commit(Changes {
                routines: vec![Stored::Changed(routine.clone())],
                new_runs: missing_runs(&before, &made, today),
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
    use crate::application::usecases::fixtures::{World, days_from_today};
    use crate::application::usecases::routine_run::create_due::{
        CreateRoutineRunsRequest, CreateRoutineRunsUseCase,
    };
    use crate::enterprise::value_objects::person_ref::PersonRef;

    fn usecase(world: &World) -> RemoveRoutineUseCase {
        RemoveRoutineUseCase::new(world.lookups(), world.store.clone())
    }

    #[tokio::test]
    async fn a_removed_routine_makes_no_more_runs_and_keeps_the_ones_already_made() {
        let world = World::new();
        let area = world.area("Animais");
        let joao = [PersonRef::Member(world.joao)];
        let routine = world.routine(&area, &joao, &[]);
        let run = world.run(&routine, today());
        world.removed_routine(&area, &joao);

        let response = usecase(&world)
            .handle(
                &world.member(world.ana, &["routine:delete"]),
                RemoveRoutineRequest { id: routine.id() },
            )
            .await
            .unwrap();
        CreateRoutineRunsUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.companies.clone(),
            world.store.clone(),
        )
        .handle(&Caller::system(None), CreateRoutineRunsRequest)
        .await
        .unwrap();

        assert!(response.data.is_removed());
        assert_eq!(world.store.runs(), [run]);
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "tasks.routine.remove");
        assert!(action.before.as_ref().unwrap()["deleted_at"].is_null());
        assert!(action.after.as_ref().unwrap()["deleted_at"].is_string());
    }

    #[tokio::test]
    async fn the_days_due_and_not_made_yet_are_made_with_the_removal() {
        let world = World::new();
        let area = world.area("Animais");
        let joao = [PersonRef::Member(world.joao)];
        let routine = world.routine_since(&area, &joao, days_from_today(-3));
        world.run(&routine, days_from_today(-3));

        usecase(&world)
            .handle(&world.owner(), RemoveRoutineRequest { id: routine.id() })
            .await
            .unwrap();

        let mut days: Vec<_> = world.store.runs().iter().map(|run| run.day).collect();
        days.sort();
        assert_eq!(days, (-3..=0).map(days_from_today).collect::<Vec<_>>());
        assert!(world.store.routine(routine.id()).unwrap().is_removed());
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
