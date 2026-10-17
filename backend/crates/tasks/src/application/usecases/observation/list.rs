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
            match request.task_id {
                Some(task_id) => {
                    visible_task(&*self.lookups.tasks, actor, task_id).await?;
                }
                None => return Err(UseCaseError::Forbidden("observation:read")),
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
            record_of: request.record_of,
        };
        let observations = self
            .observation_repository
            .list(actor.company_id(), &filter, &page)
            .await?;

        let labels = labels_of(&self.lookups, actor.company_id(), &observations.items).await?;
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
