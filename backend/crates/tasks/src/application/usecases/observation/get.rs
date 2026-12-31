use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{labels_of, visible_observation};
use crate::application::repositories::traits::observation_repository::ObservationRepository;
use crate::application::usecases::labels::{Labels, Lookups};
use crate::enterprise::entities::observation::Observation;

pub struct GetObservationRequest {
    pub id: Uuid,
}

pub struct GetObservationResponse {
    pub data: Observation,
    pub labels: Labels,
}

pub struct GetObservationUseCase {
    lookups: Lookups,
    observation_repository: Arc<dyn ObservationRepository>,
}

impl GetObservationUseCase {
    pub fn new(lookups: Lookups, observation_repository: Arc<dyn ObservationRepository>) -> Self {
        Self {
            lookups,
            observation_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetObservationRequest,
    ) -> Result<GetObservationResponse, UseCaseError> {
        let observation = visible_observation(
            &self.lookups,
            &*self.observation_repository,
            actor,
            request.id,
        )
        .await?;

        let labels = labels_of(&self.lookups, actor, std::slice::from_ref(&observation)).await?;
        Ok(GetObservationResponse {
            data: observation,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;
    use crate::enterprise::entities::observation::NewObservation;
    use crate::enterprise::value_objects::brasilia::today;
    use crate::enterprise::value_objects::observation_situation::ObservationSituation;
    use crate::enterprise::value_objects::person_ref::PersonRef;
    use crate::enterprise::value_objects::record_of::RecordOf;

    fn usecase(world: &World) -> GetObservationUseCase {
        GetObservationUseCase::new(world.lookups(), world.store.clone())
    }

    #[tokio::test]
    async fn a_reader_gets_any_observation_and_an_unknown_one_is_not_found() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let observation = world.observation(&sector, today(), ObservationSituation::Ok);
        let reader = world.member(world.joao, &["observation:read"]);

        let response = usecase(&world)
            .handle(
                &reader,
                GetObservationRequest {
                    id: observation.id(),
                },
            )
            .await
            .unwrap();
        let unknown = usecase(&world)
            .handle(&reader, GetObservationRequest { id: Uuid::now_v7() })
            .await;

        assert_eq!(response.data, observation);
        assert_eq!(
            response.labels.sector(sector.id()).unwrap().name(),
            "Oficina"
        );
        assert!(matches!(
            unknown,
            Err(UseCaseError::NotFound("observation"))
        ));
    }

    #[tokio::test]
    async fn a_responsible_of_its_run_sees_it_without_observation_read() {
        let world = World::new();
        let area = world.area("Criações");
        let sector = world.sector(&area, "Galinheiro", 7, &[]);
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &[]);
        let run = world.run(&routine, today());
        let observation = world.observation_on(RecordOf::RoutineRun(run.id), &sector);
        let request = || GetObservationRequest {
            id: observation.id(),
        };

        let his = usecase(&world)
            .handle(&world.member(world.joao, &[]), request())
            .await
            .unwrap();
        let by_pedro = usecase(&world)
            .handle(&world.member(world.pedro, &["routine:read"]), request())
            .await;

        assert_eq!(his.data, observation);
        assert!(matches!(
            by_pedro,
            Err(UseCaseError::Forbidden("observation:read"))
        ));
    }

    #[tokio::test]
    async fn the_author_or_the_tasks_responsible_sees_it_without_observation_read() {
        let world = World::new();
        let area = world.area("Barracão");
        let task = world.task(&area, &[world.joao]);
        let observation = Observation::new(
            NewObservation {
                company_id: world.company_id,
                date: None,
                record_of: RecordOf::Task(task.id()),
                sector_id: None,
                point: None,
                text: "Lâmpada trocada",
                situation: ObservationSituation::Done,
                author_id: world.pedro,
            },
            today(),
        )
        .unwrap();
        world.store.add_observation(observation.clone());
        let request = || GetObservationRequest {
            id: observation.id(),
        };

        assert!(
            usecase(&world)
                .handle(&world.member(world.pedro, &[]), request())
                .await
                .is_ok()
        );
        assert!(
            usecase(&world)
                .handle(&world.member(world.joao, &[]), request())
                .await
                .is_ok()
        );
        assert!(matches!(
            usecase(&world)
                .handle(&world.member(world.ana, &[]), request())
                .await,
            Err(UseCaseError::Forbidden("observation:read"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(world.ana, &[]),
                    GetObservationRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("observation:read"))
        ));
    }
}
