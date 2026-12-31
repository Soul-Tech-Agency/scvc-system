use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{active_routine, labels_of};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::enterprise::entities::routine::Routine;

pub struct GetRoutineRequest {
    pub id: Uuid,
}

pub struct GetRoutineResponse {
    pub data: Routine,
    pub labels: Labels,
}

pub struct GetRoutineUseCase {
    lookups: Lookups,
}

impl GetRoutineUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetRoutineRequest,
    ) -> Result<GetRoutineResponse, UseCaseError> {
        actor.require("routine:read")?;

        let routine = active_routine(&self.lookups, actor.company_id(), request.id).await?;

        let labels = labels_of(&self.lookups, actor, std::slice::from_ref(&routine)).await?;
        Ok(GetRoutineResponse {
            data: routine,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;
    use crate::enterprise::value_objects::person_ref::PersonRef;

    fn usecase(world: &World) -> GetRoutineUseCase {
        GetRoutineUseCase::new(world.lookups())
    }

    #[tokio::test]
    async fn answers_a_routine_with_its_area_and_responsibles_named() {
        let world = World::new();
        let area = world.area("Animais");
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &["Ração"]);

        let response = usecase(&world)
            .handle(
                &world.member(world.pedro, &["routine:read"]),
                GetRoutineRequest { id: routine.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data, routine);
        assert_eq!(response.labels.area(area.id()).unwrap().name(), "Animais");
        let people = response.labels.people_of(response.data.responsibles());
        assert_eq!(people[0].name.as_deref(), Some("João"));
    }

    #[tokio::test]
    async fn needs_the_permission_even_for_its_responsible() {
        let world = World::new();
        let area = world.area("Animais");
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &[]);

        let refused = usecase(&world)
            .handle(
                &world.member(world.joao, &["routine:update"]),
                GetRoutineRequest { id: routine.id() },
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Forbidden("routine:read"))
        ));
    }

    #[tokio::test]
    async fn another_companys_routine_and_a_removed_one_are_not_found() {
        let world = World::new();
        let area = world.area("Animais");
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &[]);
        let removed = world.removed_routine(&area, &[PersonRef::Member(world.joao)]);

        for (actor, id) in [
            (world.stranger(), routine.id()),
            (world.owner(), removed.id()),
            (world.owner(), Uuid::now_v7()),
        ] {
            assert!(matches!(
                usecase(&world)
                    .handle(&actor, GetRoutineRequest { id })
                    .await,
                Err(UseCaseError::NotFound("routine"))
            ));
        }
    }
}
