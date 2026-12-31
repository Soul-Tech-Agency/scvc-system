use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, UseCaseError};

use super::missing_runs;
use crate::application::repositories::traits::routine_repository::RoutineRepository;
use crate::application::repositories::traits::routine_run_repository::RoutineRunRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, UnitOfWork};
use crate::application::usecases::require_system;
use crate::enterprise::entities::routine::first_day;
use crate::enterprise::entities::routine_run::RoutineRun;
use crate::enterprise::value_objects::brasilia::today;

pub struct CreateRoutineRunsRequest;

pub struct CreateRoutineRunsResponse {
    /// How many runs were made.
    pub data: usize,
    /// Why some companies have none: one company's failure doesn't stop the rest.
    pub failures: Vec<UseCaseError>,
}

pub struct CreateRoutineRunsUseCase {
    routines: Arc<dyn RoutineRepository>,
    runs: Arc<dyn RoutineRunRepository>,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl CreateRoutineRunsUseCase {
    pub fn new(
        routines: Arc<dyn RoutineRepository>,
        runs: Arc<dyn RoutineRunRepository>,
        unit_of_work: Arc<dyn UnitOfWork>,
    ) -> Self {
        Self {
            routines,
            runs,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: CreateRoutineRunsRequest,
    ) -> Result<CreateRoutineRunsResponse, UseCaseError> {
        require_system(caller)?;

        let today = today();
        let mut made = 0;
        let mut failures = Vec::new();
        for company_id in self.routines.companies().await? {
            let actor = Actor::system(caller.request_id(), company_id);
            match self.create(&actor, today).await {
                Ok(runs) => made += runs,
                Err(error) => {
                    tracing::error!(
                        company_id = %company_id,
                        error = %error,
                        "the runs of the company's routines could not be made; the next run tries again"
                    );
                    failures.push(error);
                }
            }
        }
        Ok(CreateRoutineRunsResponse {
            data: made,
            failures,
        })
    }

    async fn create(&self, actor: &Actor, today: NaiveDate) -> Result<usize, UseCaseError> {
        let company_id = actor.company_id();
        let routines = self.routines.active(company_id).await?;
        let made = self.runs.made(company_id, first_day(today)).await?;
        let runs: Vec<RoutineRun> = routines
            .iter()
            .flat_map(|routine| missing_runs(routine, &made, today))
            .collect();
        if runs.is_empty() {
            return Ok(0);
        }

        let count = runs.len();
        let action =
            ActionPerformed::new(actor, "tasks.routine_run.create_due", "company", company_id)
                .after(json!({ "runs": count }));
        self.unit_of_work
            .commit(Changes {
                new_runs: runs,
                actions: vec![action],
                ..Changes::default()
            })
            .await?;
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today};
    use crate::enterprise::value_objects::person_ref::PersonRef;

    fn usecase(world: &World) -> CreateRoutineRunsUseCase {
        CreateRoutineRunsUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
        )
    }

    async fn run(world: &World) -> usize {
        let response = usecase(world)
            .handle(&Caller::system(None), CreateRoutineRunsRequest)
            .await
            .unwrap();
        assert!(response.failures.is_empty());
        response.data
    }

    fn days(world: &World, routine_id: Uuid) -> Vec<NaiveDate> {
        let mut days: Vec<NaiveDate> = world
            .store
            .runs()
            .iter()
            .filter(|run| run.routine_id == routine_id)
            .map(|run| run.day)
            .collect();
        days.sort();
        days
    }

    #[tokio::test]
    async fn makes_the_runs_that_are_missing_of_the_last_days_once() {
        let world = World::new();
        let area = world.area("Animais");
        let joao = [PersonRef::Member(world.joao)];
        let old = world.routine_since(&area, &joao, days_from_today(-20));
        let recent = world.routine_since(&area, &joao, days_from_today(-1));
        world.run(&old, days_from_today(-2));

        let first = run(&world).await;
        let again = run(&world).await;

        assert_eq!((first, again), (8, 0));
        assert_eq!(
            days(&world, old.id()),
            (-6..=0).map(days_from_today).collect::<Vec<_>>()
        );
        assert_eq!(
            days(&world, recent.id()),
            [days_from_today(-1), days_from_today(0)]
        );
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "tasks.routine_run.create_due");
        assert_eq!(actions[0].after.as_ref().unwrap()["runs"], 8);
    }

    #[tokio::test]
    async fn each_company_has_its_own_runs_and_its_own_record() {
        let world = World::new();
        let area = world.area("Animais");
        world.routine(&area, &[PersonRef::Member(world.joao)], &[]);
        let other = World {
            store: world.store.clone(),
            ..World::new()
        };
        let other_area = other.area("Pátio");
        other.routine(&other_area, &[PersonRef::Member(other.joao)], &[]);

        assert_eq!(run(&world).await, 2);

        let mut companies: Vec<Uuid> = world.store.runs().iter().map(|r| r.company_id).collect();
        companies.sort();
        let mut expected = vec![world.company_id, other.company_id];
        expected.sort();
        assert_eq!(companies, expected);
        let mut recorded: Vec<Uuid> = world
            .store
            .actions()
            .iter()
            .map(|action| action.entity_id)
            .collect();
        recorded.sort();
        assert_eq!(recorded, expected);
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let world = World::new();

        let refused = usecase(&world)
            .handle(world.owner().caller(), CreateRoutineRunsRequest)
            .await;

        assert!(matches!(refused, Err(UseCaseError::Forbidden("system"))));
    }
}
