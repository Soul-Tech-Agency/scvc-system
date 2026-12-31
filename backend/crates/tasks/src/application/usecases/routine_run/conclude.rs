use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{labels_of, run_state, visible_run};
use crate::application::repositories::traits::unit_of_work::{Changes, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::enterprise::entities::routine_run::{Conclusion, RoutineRun};

pub struct ConcludeRoutineRunRequest {
    pub id: Uuid,
    pub checked_item_ids: Vec<Uuid>,
}

pub struct ConcludeRoutineRunResponse {
    pub data: RoutineRun,
    pub labels: Labels,
}

pub struct ConcludeRoutineRunUseCase {
    lookups: Lookups,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl ConcludeRoutineRunUseCase {
    pub fn new(lookups: Lookups, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
        Self {
            lookups,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ConcludeRoutineRunRequest,
    ) -> Result<ConcludeRoutineRunResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        let before = visible_run(&self.lookups, actor, request.id, "routine:update").await?;

        let mut run = before.clone();
        run.conclude(
            &request.checked_item_ids,
            Conclusion {
                by: user_id,
                at: shared_kernel::now(),
            },
        )?;
        let action =
            ActionPerformed::new(actor, "tasks.routine_run.conclude", "routine_run", run.id)
                .before(run_state(&before))
                .after(run_state(&run));
        self.unit_of_work
            .commit(Changes {
                runs: vec![run.clone()],
                actions: vec![action],
                ..Changes::default()
            })
            .await?;

        let labels = labels_of(&self.lookups, actor, std::slice::from_ref(&run)).await?;
        Ok(ConcludeRoutineRunResponse { data: run, labels })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::{DomainError, RepositoryError};

    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today, integration};
    use crate::enterprise::value_objects::person_ref::PersonRef;

    fn usecase(world: &World) -> ConcludeRoutineRunUseCase {
        ConcludeRoutineRunUseCase::new(world.lookups(), world.store.clone())
    }

    fn todays_run(world: &World, responsible: PersonRef) -> RoutineRun {
        let area = world.area("Animais");
        let routine = world.routine(&area, &[responsible], &["Ração", "Água", "Ovos"]);
        world.run(&routine, days_from_today(0))
    }

    fn request(run: &RoutineRun, checked: &[usize]) -> ConcludeRoutineRunRequest {
        ConcludeRoutineRunRequest {
            id: run.id,
            checked_item_ids: checked
                .iter()
                .map(|index| run.items[*index].item_id)
                .collect(),
        }
    }

    #[tokio::test]
    async fn its_responsible_concludes_it_with_an_item_left_unchecked() {
        let world = World::new();
        let run = todays_run(&world, PersonRef::Member(world.joao));

        let response = usecase(&world)
            .handle(&world.member(world.joao, &[]), request(&run, &[0, 1]))
            .await
            .unwrap();

        assert_eq!(
            response.data.conclusion.map(|conclusion| conclusion.by),
            Some(world.joao)
        );
        assert!(!response.data.is_late());
        assert_eq!(
            response.labels.person(world.joao).name.as_deref(),
            Some("João")
        );
        let stored = world.store.run(run.id).unwrap();
        assert_eq!(stored.version, run.version + 1);
        let checked: Vec<bool> = stored.items.iter().map(|item| item.checked).collect();
        assert_eq!(checked, [true, true, false]);
        let action = &world.store.actions()[0];
        assert_eq!(
            (action.action.as_str(), action.entity.as_str()),
            ("tasks.routine_run.conclude", "routine_run")
        );
        assert_eq!(action.before.as_ref().unwrap()["status"], "pending");
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["status"], "done");
        assert_eq!(after["items"][2], json!({"text": "Ovos", "checked": false}));
    }

    #[tokio::test]
    async fn yesterdays_run_is_concluded_late_and_only_once() {
        let world = World::new();
        let area = world.area("Animais");
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &[]);
        let run = world.run(&routine, days_from_today(-1));

        let late = usecase(&world)
            .handle(&world.member(world.joao, &[]), request(&run, &[]))
            .await
            .unwrap();
        let again = usecase(&world)
            .handle(&world.owner(), request(&run, &[]))
            .await;

        assert!(late.data.is_late());
        assert!(matches!(
            again,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "run_concluded",
                ..
            }))
        ));
        assert_eq!(world.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn an_employee_linked_to_the_caller_concludes_as_the_user() {
        let world = World::new();
        let luiz = Uuid::now_v7();
        world.employees.hire(
            world.company_id,
            luiz,
            "Luiz",
            days_from_today(-90),
            Some(world.pedro),
        );
        let run = todays_run(&world, PersonRef::Employee(luiz));

        let response = usecase(&world)
            .handle(&world.member(world.pedro, &[]), request(&run, &[]))
            .await
            .unwrap();

        assert_eq!(
            response.data.conclusion.map(|conclusion| conclusion.by),
            Some(world.pedro)
        );
    }

    #[tokio::test]
    async fn needs_the_permission_or_the_responsibility_and_a_logged_in_member() {
        let world = World::new();
        let run = todays_run(&world, PersonRef::Member(world.joao));

        let reader = usecase(&world)
            .handle(
                &world.member(world.pedro, &["routine:read"]),
                request(&run, &[]),
            )
            .await;
        let key = usecase(&world)
            .handle(
                &integration(world.company_id, &["routine:read", "routine:update"]),
                request(&run, &[]),
            )
            .await;
        let stranger = usecase(&world)
            .handle(&world.stranger(), request(&run, &[]))
            .await;
        let manager = usecase(&world)
            .handle(
                &world.member(world.pedro, &["routine:update"]),
                request(&run, &[]),
            )
            .await;

        assert!(matches!(
            reader,
            Err(UseCaseError::Forbidden("routine:update"))
        ));
        assert!(matches!(key, Err(UseCaseError::Forbidden("user"))));
        assert!(matches!(
            stranger,
            Err(UseCaseError::NotFound("routine_run"))
        ));
        assert!(manager.is_ok());
    }

    #[tokio::test]
    async fn an_item_of_another_run_is_refused() {
        let world = World::new();
        let run = todays_run(&world, PersonRef::Member(world.joao));

        let refused = usecase(&world)
            .handle(
                &world.owner(),
                ConcludeRoutineRunRequest {
                    id: run.id,
                    checked_item_ids: vec![Uuid::now_v7()],
                },
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "checked_item_ids",
                ..
            }))
        ));
        assert_eq!(world.store.run(run.id), Some(run));
    }

    #[tokio::test]
    async fn two_people_at_the_same_time_conclude_it_once() {
        let world = World::new();
        let run = todays_run(&world, PersonRef::Member(world.joao));
        let mut by_joao = run.clone();
        let mut by_ana = run;
        for (run, by) in [(&mut by_joao, world.joao), (&mut by_ana, world.ana)] {
            let at = shared_kernel::now();
            run.conclude(&[], Conclusion { by, at }).unwrap();
        }
        let concluded = |run: RoutineRun| Changes {
            runs: vec![run],
            ..Changes::default()
        };

        world.store.commit(concluded(by_joao)).await.unwrap();
        let second = world.store.commit(concluded(by_ana)).await;

        assert!(matches!(second, Err(RepositoryError::Conflict(_))));
    }
}
