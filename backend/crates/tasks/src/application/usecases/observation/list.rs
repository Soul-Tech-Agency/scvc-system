use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::labels_of;
use crate::application::repositories::traits::observation_repository::{
    ObservationFilter, ObservationRepository, RecordKind,
};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::page_request;
use crate::application::usecases::routine_run::visible_run;
use crate::application::usecases::task::visible_task;
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::value_objects::observation_situation::ObservationSituation;

pub struct ListObservationsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub area_id: Option<Uuid>,
    pub sector_id: Option<Uuid>,
    pub situations: Vec<ObservationSituation>,
    pub author_id: Option<Uuid>,
    pub task_id: Option<Uuid>,
    pub routine_run_id: Option<Uuid>,
    pub record_of: Option<RecordKind>,
}

pub struct ListObservationsResponse {
    pub data: Vec<Observation>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListObservationsUseCase {
    lookups: Lookups,
    observation_repository: Arc<dyn ObservationRepository>,
}

impl ListObservationsUseCase {
    pub fn new(lookups: Lookups, observation_repository: Arc<dyn ObservationRepository>) -> Self {
        Self {
            lookups,
            observation_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListObservationsRequest,
    ) -> Result<ListObservationsResponse, UseCaseError> {
        if !actor.has("observation:read") {
            match (request.task_id, request.routine_run_id) {
                (Some(task_id), _) => {
                    visible_task(&self.lookups, actor, task_id).await?;
                }
                (None, Some(run_id)) => {
                    visible_run(&self.lookups, actor, run_id, "observation:read").await?;
                }
                (None, None) => return Err(UseCaseError::Forbidden("observation:read")),
            }
        }

        let page = page_request(request.page, request.per_page)?;
        let filter = ObservationFilter {
            from: request.from,
            to: request.to,
            area_id: request.area_id,
            sector_id: request.sector_id,
            situations: request.situations,
            author_id: request.author_id,
            task_id: request.task_id,
            routine_run_id: request.routine_run_id,
            record_of: request.record_of,
        };
        let observations = self
            .observation_repository
            .list(actor.company_id(), &filter, &page)
            .await?;

        let labels = labels_of(&self.lookups, actor, &observations.items).await?;
        Ok(ListObservationsResponse {
            data: observations.items,
            meta: PageMeta::new(&page, observations.total),
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today};
    use crate::enterprise::entities::observation::NewObservation;
    use crate::enterprise::value_objects::brasilia::today;
    use crate::enterprise::value_objects::person_ref::PersonRef;
    use crate::enterprise::value_objects::record_of::RecordOf;

    fn request() -> ListObservationsRequest {
        ListObservationsRequest {
            page: None,
            per_page: None,
            from: None,
            to: None,
            area_id: None,
            sector_id: None,
            situations: Vec::new(),
            author_id: None,
            task_id: None,
            routine_run_id: None,
            record_of: None,
        }
    }

    fn usecase(world: &World) -> ListObservationsUseCase {
        ListObservationsUseCase::new(world.lookups(), world.store.clone())
    }

    #[tokio::test]
    async fn a_reader_lists_newest_first_with_filters() {
        let world = World::new();
        let area = world.area("Barracão");
        let oficina = world.sector(&area, "Oficina", 7, &[]);
        let deposito = world.sector(&area, "Depósito", 7, &[]);
        let old = world.observation(&oficina, days_from_today(-2), ObservationSituation::Minor);
        let recent = world.observation(&deposito, today(), ObservationSituation::Severe);
        let reader = world.member(world.joao, &["observation:read"]);

        let all = usecase(&world).handle(&reader, request()).await.unwrap();
        let severe = usecase(&world)
            .handle(
                &reader,
                ListObservationsRequest {
                    situations: vec![ObservationSituation::Severe, ObservationSituation::Moderate],
                    ..request()
                },
            )
            .await
            .unwrap();
        let in_oficina = usecase(&world)
            .handle(
                &reader,
                ListObservationsRequest {
                    sector_id: Some(oficina.id()),
                    area_id: Some(area.id()),
                    to: Some(days_from_today(-1)),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(all.data, [recent.clone(), old.clone()]);
        assert_eq!(severe.data, [recent]);
        assert_eq!(in_oficina.data, [old]);
    }

    #[tokio::test]
    async fn the_responsible_lists_his_tasks_observations_only() {
        let world = World::new();
        let area = world.area("Barracão");
        let task = world.task(&area, &[world.joao]);
        let other = world.task(&area, &[world.pedro]);
        let on_task = Observation::new(
            NewObservation {
                company_id: world.company_id,
                date: None,
                record_of: RecordOf::Task(task.id()),
                sector_id: None,
                point: None,
                text: "Feito",
                situation: ObservationSituation::Done,
                author_id: world.joao,
            },
            today(),
        )
        .unwrap();
        world.store.add_observation(on_task.clone());
        let joao = world.member(world.joao, &[]);

        let his = usecase(&world)
            .handle(
                &joao,
                ListObservationsRequest {
                    task_id: Some(task.id()),
                    ..request()
                },
            )
            .await
            .unwrap();
        let others = usecase(&world)
            .handle(
                &joao,
                ListObservationsRequest {
                    task_id: Some(other.id()),
                    ..request()
                },
            )
            .await;
        let everything = usecase(&world).handle(&joao, request()).await;

        assert_eq!(his.data, [on_task]);
        assert!(matches!(others, Err(UseCaseError::Forbidden(_))));
        assert!(matches!(
            everything,
            Err(UseCaseError::Forbidden("observation:read"))
        ));
    }

    #[tokio::test]
    async fn the_responsible_lists_the_observations_of_his_run_only() {
        let world = World::new();
        let area = world.area("Criações");
        let sector = world.sector(&area, "Galinheiro", 7, &[]);
        let run_of = |user_id: Uuid| {
            let routine = world.routine(&area, &[PersonRef::Member(user_id)], &[]);
            world.run(&routine, today())
        };
        let (his, other) = (run_of(world.joao), run_of(world.pedro));
        let on_his = world.observation_on(RecordOf::RoutineRun(his.id), &sector);
        let on_other = world.observation_on(RecordOf::RoutineRun(other.id), &sector);
        world.observation(&sector, today(), ObservationSituation::Ok);
        let joao = world.member(world.joao, &[]);
        let of_run = |run_id: Uuid| ListObservationsRequest {
            routine_run_id: Some(run_id),
            ..request()
        };

        let listed = usecase(&world).handle(&joao, of_run(his.id)).await.unwrap();
        let refused = usecase(&world).handle(&joao, of_run(other.id)).await;
        let on_runs = usecase(&world)
            .handle(
                &world.owner(),
                ListObservationsRequest {
                    record_of: Some(RecordKind::RoutineRun),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(listed.data, std::slice::from_ref(&on_his));
        assert!(matches!(
            refused,
            Err(UseCaseError::Forbidden("observation:read"))
        ));
        assert_eq!(on_runs.data, [on_other, on_his]);
    }

    #[tokio::test]
    async fn the_same_day_comes_newest_first_and_pages_keep_that_order() {
        let world = World::new();
        let area = world.area("Barracão");
        let oficina = world.sector(&area, "Oficina", 7, &[]);
        let first = world.observation(&oficina, today(), ObservationSituation::Ok);
        let second = world.observation(&oficina, today(), ObservationSituation::Minor);
        let third = world.observation(&oficina, today(), ObservationSituation::Done);
        let older = world.observation(&oficina, days_from_today(-1), ObservationSituation::Ok);
        let reader = world.member(world.joao, &["observation:read"]);

        let page_one = usecase(&world)
            .handle(
                &reader,
                ListObservationsRequest {
                    page: Some(1),
                    per_page: Some(2),
                    ..request()
                },
            )
            .await
            .unwrap();
        let page_two = usecase(&world)
            .handle(
                &reader,
                ListObservationsRequest {
                    page: Some(2),
                    per_page: Some(2),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(page_one.data, [third, second]);
        assert_eq!(page_two.data, [first, older]);
        assert_eq!(page_one.meta.total, 4);
    }

    #[tokio::test]
    async fn the_page_bounds_are_checked() {
        let world = World::new();
        let reader = world.member(world.joao, &["observation:read"]);
        let paged = |page: Option<u32>, per_page: Option<u32>| ListObservationsRequest {
            page,
            per_page,
            ..request()
        };

        for (page, per_page) in [(Some(0), None), (None, Some(0)), (None, Some(101))] {
            assert!(matches!(
                usecase(&world).handle(&reader, paged(page, per_page)).await,
                Err(UseCaseError::Domain(
                    shared_kernel::DomainError::Invalid { .. }
                ))
            ));
        }
        assert!(
            usecase(&world)
                .handle(&reader, paged(None, Some(100)))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn filters_by_author_the_kind_of_record_and_the_start_day() {
        let world = World::new();
        let area = world.area("Barracão");
        let oficina = world.sector(&area, "Oficina", 7, &[]);
        let task = world.task(&area, &[world.joao]);
        let inspected = world.observation(&oficina, today(), ObservationSituation::Ok);
        let on_task = Observation::new(
            NewObservation {
                company_id: world.company_id,
                date: Some(days_from_today(-3)),
                record_of: RecordOf::Task(task.id()),
                sector_id: None,
                point: None,
                text: "Feito",
                situation: ObservationSituation::Done,
                author_id: world.joao,
            },
            today(),
        )
        .unwrap();
        world.store.add_observation(on_task.clone());
        let reader = world.member(world.pedro, &["observation:read"]);
        let list = |request: ListObservationsRequest| {
            let usecase = usecase(&world);
            let reader = reader.clone();
            async move { usecase.handle(&reader, request).await.unwrap().data }
        };

        let by_joao = list(ListObservationsRequest {
            author_id: Some(world.joao),
            ..request()
        })
        .await;
        let inspections = list(ListObservationsRequest {
            record_of: Some(RecordKind::Inspection),
            ..request()
        })
        .await;
        let on_tasks = list(ListObservationsRequest {
            record_of: Some(RecordKind::Task),
            ..request()
        })
        .await;
        let since_yesterday = list(ListObservationsRequest {
            from: Some(days_from_today(-1)),
            ..request()
        })
        .await;

        assert_eq!(by_joao, std::slice::from_ref(&on_task));
        assert_eq!(inspections, std::slice::from_ref(&inspected));
        assert_eq!(on_tasks, [on_task]);
        assert_eq!(since_yesterday, [inspected]);
    }

    #[tokio::test]
    async fn the_responsible_filters_stay_inside_his_task_and_a_key_needs_observation_read() {
        let world = World::new();
        let area = world.area("Barracão");
        let task = world.task(&area, &[world.joao]);
        let other = world.task(&area, &[world.pedro]);
        let record = |task_id: Uuid, situation: ObservationSituation| {
            let observation = Observation::new(
                NewObservation {
                    company_id: world.company_id,
                    date: None,
                    record_of: RecordOf::Task(task_id),
                    sector_id: None,
                    point: None,
                    text: "Visto",
                    situation,
                    author_id: world.pedro,
                },
                today(),
            )
            .unwrap();
            world.store.add_observation(observation.clone());
            observation
        };
        let mine_ok = record(task.id(), ObservationSituation::Ok);
        record(task.id(), ObservationSituation::Done);
        record(other.id(), ObservationSituation::Ok);
        let joao = world.member(world.joao, &[]);

        let only_ok = usecase(&world)
            .handle(
                &joao,
                ListObservationsRequest {
                    task_id: Some(task.id()),
                    situations: vec![ObservationSituation::Ok],
                    ..request()
                },
            )
            .await
            .unwrap();
        let by_key = usecase(&world)
            .handle(
                &crate::application::usecases::fixtures::integration(
                    world.company_id,
                    &["task:read"],
                ),
                request(),
            )
            .await;

        assert_eq!(only_ok.data, [mine_ok]);
        assert!(matches!(
            by_key,
            Err(UseCaseError::Forbidden("observation:read"))
        ));
    }

    #[tokio::test]
    async fn another_company_sees_none() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        world.observation(&sector, today(), ObservationSituation::Ok);

        let response = usecase(&world)
            .handle(&world.stranger(), request())
            .await
            .unwrap();

        assert!(response.data.is_empty());
    }
}
