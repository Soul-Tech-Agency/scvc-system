use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{labels_of, visible_run};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::enterprise::entities::routine_run::RoutineRun;

pub struct GetRoutineRunRequest {
    pub id: Uuid,
}

pub struct GetRoutineRunResponse {
    pub data: RoutineRun,
    pub labels: Labels,
}

pub struct GetRoutineRunUseCase {
    lookups: Lookups,
}

impl GetRoutineRunUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetRoutineRunRequest,
    ) -> Result<GetRoutineRunResponse, UseCaseError> {
        let run = visible_run(&self.lookups, actor, request.id, "routine:read").await?;

        let labels = labels_of(&self.lookups, actor, std::slice::from_ref(&run)).await?;
        Ok(GetRoutineRunResponse { data: run, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, integration};
    use crate::enterprise::value_objects::brasilia::today;
    use crate::enterprise::value_objects::person_ref::PersonRef;

    fn usecase(world: &World) -> GetRoutineRunUseCase {
        GetRoutineRunUseCase::new(world.lookups())
    }

    #[tokio::test]
    async fn its_responsible_opens_it_without_the_permission() {
        let world = World::new();
        let area = world.area("Animais");
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &["Ração"]);
        let run = world.run(&routine, today());
        let request = || GetRoutineRunRequest { id: run.id };

        let joao = usecase(&world)
            .handle(&world.member(world.joao, &[]), request())
            .await
            .unwrap();
        let pedro = usecase(&world)
            .handle(&world.member(world.pedro, &["task:read"]), request())
            .await;
        let reader = usecase(&world)
            .handle(&world.member(world.pedro, &["routine:read"]), request())
            .await
            .unwrap();
        let key = usecase(&world)
            .handle(&integration(world.company_id, &["routine:read"]), request())
            .await
            .unwrap();

        assert_eq!(joao.data, run);
        assert!(
            joao.labels
                .me()
                .is_some_and(|me| joao.data.is_responsible(&me))
        );
        assert!(matches!(
            pedro,
            Err(UseCaseError::Forbidden("routine:read"))
        ));
        assert!(
            reader
                .labels
                .me()
                .is_some_and(|me| !reader.data.is_responsible(&me))
        );
        assert!(key.labels.me().is_none());
    }

    #[tokio::test]
    async fn an_unknown_run_is_not_found_only_for_who_may_read_them() {
        let world = World::new();
        let area = world.area("Animais");
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &[]);
        let run = world.run(&routine, today());

        for (actor, id) in [(world.stranger(), run.id), (world.owner(), Uuid::now_v7())] {
            assert!(matches!(
                usecase(&world)
                    .handle(&actor, GetRoutineRunRequest { id })
                    .await,
                Err(UseCaseError::NotFound("routine_run"))
            ));
        }
        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(world.joao, &[]),
                    GetRoutineRunRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("routine:read"))
        ));
    }
}
