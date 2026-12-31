use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{SentRecurrence, active_routine, labels_of, routine_state};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::require_active_area;
use crate::application::usecases::responsibles::{self, Choice};
use crate::application::usecases::routine_run::missing_runs;
use crate::application::usecases::task::require_sector_of_area;
use crate::enterprise::entities::routine::{ItemInput, Routine, first_day};
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::people::RESPONSIBLES;
use crate::enterprise::value_objects::person_ref::PersonRef;

pub struct UpdateRoutineRequest {
    pub id: Uuid,
    pub title: Option<String>,
    pub area_id: Option<Uuid>,
    pub sector_id: Option<Option<Uuid>>,
    pub responsibles: Option<Vec<PersonRef>>,
    pub recurrence: Option<SentRecurrence>,
    pub start_date: Option<NaiveDate>,
    /// The whole list, in order; absent = unchanged, `[]` clears.
    pub items: Option<Vec<ItemInput>>,
}

pub struct UpdateRoutineResponse {
    pub data: Routine,
    pub labels: Labels,
}

pub struct UpdateRoutineUseCase {
    lookups: Lookups,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl UpdateRoutineUseCase {
    pub fn new(lookups: Lookups, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
        Self {
            lookups,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateRoutineRequest,
    ) -> Result<UpdateRoutineResponse, UseCaseError> {
        actor.require("routine:update")?;

        let company_id = actor.company_id();
        let before = active_routine(&self.lookups, company_id, request.id).await?;
        let mut routine = before.clone();
        let today = today();
        if let Some(title) = request.title.as_deref() {
            routine.rename(title)?;
        }
        if let Some(people) = request.responsibles {
            let choice = Choice {
                rules: &RESPONSIBLES,
                people,
            };
            let people = responsibles::chosen(&self.lookups, company_id, &choice, today).await?;
            routine.set_responsibles(&people)?;
        }
        if let Some(recurrence) = &request.recurrence {
            routine.set_recurrence(recurrence.checked()?);
        }
        if let Some(start_date) = request.start_date {
            routine.set_start_date(start_date);
        }
        if let Some(items) = &request.items {
            routine.set_items(items)?;
        }
        routine.place(
            request.area_id.unwrap_or(routine.area_id()),
            request.sector_id.unwrap_or(routine.sector_id()),
        );

        if routine != before {
            self.save(actor, &before, &mut routine, today).await?;
        }

        let labels = labels_of(&self.lookups, actor, std::slice::from_ref(&routine)).await?;
        Ok(UpdateRoutineResponse {
            data: routine,
            labels,
        })
    }

    async fn save(
        &self,
        actor: &Actor,
        before: &Routine,
        routine: &mut Routine,
        today: NaiveDate,
    ) -> Result<(), UseCaseError> {
        let company_id = actor.company_id();
        if routine.area_id() != before.area_id() {
            require_active_area(&*self.lookups.areas, company_id, routine.area_id()).await?;
        }
        if routine.area_id() != before.area_id() || routine.sector_id() != before.sector_id() {
            require_sector_of_area(
                &*self.lookups.sectors,
                company_id,
                Some(routine.area_id()),
                routine.sector_id(),
            )
            .await?;
        }
        let kept = responsibles::canonical(&self.lookups, company_id, before.responsibles(), today)
            .await?;
        responsibles::require_current(
            &self.lookups,
            company_id,
            &responsibles::added(&kept, routine.responsibles()),
            RESPONSIBLES.field,
            today,
        )
        .await?;

        routine.changed_on(today);
        let made = self.lookups.runs.made(company_id, first_day(today)).await?;
        let action = ActionPerformed::new(actor, "tasks.routine.update", "routine", routine.id())
            .before(routine_state(before))
            .after(routine_state(routine));
        self.unit_of_work
            .commit(Changes {
                routines: vec![Stored::Changed(routine.clone())],
                new_runs: missing_runs(before, &made, today),
                actions: vec![action],
                ..Changes::default()
            })
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::{Caller, DomainError};

    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today};
    use crate::application::usecases::routine_run::create_due::{
        CreateRoutineRunsRequest, CreateRoutineRunsUseCase,
    };
    use crate::enterprise::value_objects::recurrence::RecurrenceKind;

    fn usecase(world: &World) -> UpdateRoutineUseCase {
        UpdateRoutineUseCase::new(world.lookups(), world.store.clone())
    }

    fn change(id: Uuid) -> UpdateRoutineRequest {
        UpdateRoutineRequest {
            id,
            title: None,
            area_id: None,
            sector_id: None,
            responsibles: None,
            recurrence: None,
            start_date: None,
            items: None,
        }
    }

    async fn run_the_job(world: &World) {
        CreateRoutineRunsUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.companies.clone(),
            world.store.clone(),
        )
        .handle(&Caller::system(None), CreateRoutineRunsRequest)
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn todays_run_keeps_what_the_routine_was_and_the_change_waits_for_tomorrow() {
        let world = World::new();
        let area = world.area("Animais");
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &["Ração"]);

        let response = usecase(&world)
            .handle(
                &world.member(world.ana, &["routine:update"]),
                UpdateRoutineRequest {
                    title: Some("Tratar as galinhas e os patos".to_string()),
                    items: Some(vec![ItemInput {
                        id: None,
                        text: "Milho".to_string(),
                    }]),
                    ..change(routine.id())
                },
            )
            .await
            .unwrap();
        run_the_job(&world).await;

        assert_eq!(response.data.title(), "Tratar as galinhas e os patos");
        let runs = world.store.runs();
        assert_eq!(runs.len(), 1);
        assert_eq!(
            (runs[0].day, runs[0].title.as_str()),
            (today(), "Tratar as galinhas")
        );
        assert_eq!(runs[0].items[0].text, "Ração");
        let saved = world.store.routine(routine.id()).unwrap();
        assert_eq!(saved.due_days(days_from_today(1)), [days_from_today(1)]);
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "tasks.routine.update");
        assert_eq!(action.before.as_ref().unwrap()["items"], json!(["Ração"]));
        assert_eq!(action.after.as_ref().unwrap()["items"], json!(["Milho"]));
    }

    #[tokio::test]
    async fn a_recurrence_that_becomes_due_today_makes_no_run_today() {
        let world = World::new();
        let area = world.area("Animais");
        let joao = [PersonRef::Member(world.joao)];
        let routine = world.routine_since(&area, &joao, days_from_today(3));

        usecase(&world)
            .handle(
                &world.owner(),
                UpdateRoutineRequest {
                    start_date: Some(today()),
                    recurrence: Some(SentRecurrence {
                        kind: RecurrenceKind::EveryNDays,
                        every_days: Some(2),
                        weekdays: Vec::new(),
                    }),
                    ..change(routine.id())
                },
            )
            .await
            .unwrap();
        run_the_job(&world).await;

        assert!(world.store.runs().is_empty());
        let saved = world.store.routine(routine.id()).unwrap();
        assert_eq!(saved.due_days(days_from_today(2)), [days_from_today(2)]);
    }

    #[tokio::test]
    async fn the_days_due_and_not_made_yet_come_from_the_routine_as_it_was() {
        let world = World::new();
        let area = world.area("Animais");
        let joao = [PersonRef::Member(world.joao)];
        let routine = world.routine_since(&area, &joao, days_from_today(-3));

        usecase(&world)
            .handle(
                &world.owner(),
                UpdateRoutineRequest {
                    title: Some("Tratar os patos".to_string()),
                    ..change(routine.id())
                },
            )
            .await
            .unwrap();
        run_the_job(&world).await;

        let mut made: Vec<_> = world
            .store
            .runs()
            .into_iter()
            .map(|run| (run.day, run.title))
            .collect();
        made.sort();
        let expected: Vec<_> = (-3..=0)
            .map(|offset| (days_from_today(offset), "Tratar as galinhas".to_string()))
            .collect();
        assert_eq!(made, expected);
    }

    #[tokio::test]
    async fn an_unchanged_routine_writes_nothing() {
        let world = World::new();
        let area = world.area("Animais");
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &["Ração"]);
        let same = routine.items()[0].clone();

        usecase(&world)
            .handle(
                &world.owner(),
                UpdateRoutineRequest {
                    title: Some(format!(" {} ", routine.title())),
                    responsibles: Some(vec![PersonRef::Member(world.joao)]),
                    items: Some(vec![ItemInput {
                        id: Some(same.id),
                        text: same.text,
                    }]),
                    ..change(routine.id())
                },
            )
            .await
            .unwrap();

        assert!(world.store.actions().is_empty());
        assert!(world.store.runs().is_empty());
        assert_eq!(world.store.routine(routine.id()), Some(routine));
    }

    #[tokio::test]
    async fn a_responsible_who_left_is_kept_and_only_the_added_one_must_be_current() {
        let world = World::new();
        let area = world.area("Animais");
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &[]);
        world.members.leave(world.company_id, world.joao);
        world.members.leave(world.company_id, world.pedro);
        let with = |people: Vec<PersonRef>| UpdateRoutineRequest {
            responsibles: Some(people),
            ..change(routine.id())
        };

        let kept = usecase(&world)
            .handle(
                &world.owner(),
                with(vec![
                    PersonRef::Member(world.joao),
                    PersonRef::Member(world.ana),
                ]),
            )
            .await;
        let added = usecase(&world)
            .handle(
                &world.owner(),
                with(vec![
                    PersonRef::Member(world.joao),
                    PersonRef::Member(world.pedro),
                ]),
            )
            .await;

        assert!(kept.is_ok());
        assert!(matches!(
            added,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "responsibles",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_routine_of_a_removed_area_keeps_it_and_a_new_place_must_be_active() {
        let world = World::new();
        let (animais, patio) = (world.area("Animais"), world.area("Pátio"));
        let galinheiro = world.sector(&animais, "Galinheiro", 1, &[]);
        let gone = world.removed_area("Curral");
        let routine = world.routine(&gone, &[PersonRef::Member(world.joao)], &[]);

        let renamed = usecase(&world)
            .handle(
                &world.owner(),
                UpdateRoutineRequest {
                    title: Some("Limpar o curral".to_string()),
                    ..change(routine.id())
                },
            )
            .await;
        let other_sector = usecase(&world)
            .handle(
                &world.owner(),
                UpdateRoutineRequest {
                    area_id: Some(patio.id()),
                    sector_id: Some(Some(galinheiro.id())),
                    ..change(routine.id())
                },
            )
            .await;
        let moved = usecase(&world)
            .handle(
                &world.owner(),
                UpdateRoutineRequest {
                    area_id: Some(animais.id()),
                    sector_id: Some(Some(galinheiro.id())),
                    ..change(routine.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(renamed.unwrap().data.area_id(), gone.id());
        assert!(matches!(
            other_sector,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "sector_id",
                ..
            }))
        ));
        assert_eq!(moved.data.sector_id(), Some(galinheiro.id()));
    }

    #[tokio::test]
    async fn needs_the_permission_and_a_routine_of_the_company() {
        let world = World::new();
        let area = world.area("Animais");
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &[]);

        let responsible = usecase(&world)
            .handle(
                &world.member(world.joao, &["routine:read"]),
                change(routine.id()),
            )
            .await;
        let stranger = usecase(&world)
            .handle(&world.stranger(), change(routine.id()))
            .await;

        assert!(matches!(
            responsible,
            Err(UseCaseError::Forbidden("routine:update"))
        ));
        assert!(matches!(stranger, Err(UseCaseError::NotFound("routine"))));
    }
}
