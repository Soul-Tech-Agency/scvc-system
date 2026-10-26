use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{labels_of, visible_task};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::enterprise::entities::task::Task;

pub struct GetTaskRequest {
    pub id: Uuid,
}

pub struct GetTaskResponse {
    pub data: Task,
    pub labels: Labels,
}

pub struct GetTaskUseCase {
    lookups: Lookups,
}

impl GetTaskUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTaskRequest,
    ) -> Result<GetTaskResponse, UseCaseError> {
        let task = visible_task(&*self.lookups.tasks, actor, request.id).await?;

        let labels = labels_of(
            &self.lookups,
            actor.company_id(),
            std::slice::from_ref(&task),
        )
        .await?;
        Ok(GetTaskResponse { data: task, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    #[tokio::test]
    async fn a_reader_gets_any_task_with_its_area_and_people_named() {
        let world = World::new();
        let area = world.area("Silos e Armazenagem");
        let task = world.task(&area, &[world.joao, world.pedro]);
        world.members.leave(world.company_id, world.pedro);

        let response = GetTaskUseCase::new(world.lookups())
            .handle(
                &world.member(world.ana, &["task:read"]),
                GetTaskRequest { id: task.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data, task);
        assert_eq!(
            response.labels.area(area.id()).unwrap().name(),
            "Silos e Armazenagem"
        );
        assert!(response.labels.person(world.joao).member);
        assert!(!response.labels.person(world.pedro).member);
    }

    #[tokio::test]
    async fn a_responsible_without_task_read_gets_his_task_only() {
        let world = World::new();
        let area = world.area("Geral");
        let his = world.task(&area, &[world.joao]);
        let other = world.task(&area, &[world.pedro]);
        let joao = world.member(world.joao, &[]);
        let usecase = GetTaskUseCase::new(world.lookups());

        assert!(
            usecase
                .handle(&joao, GetTaskRequest { id: his.id() })
                .await
                .is_ok()
        );
        for id in [other.id(), Uuid::now_v7()] {
            assert!(matches!(
                usecase.handle(&joao, GetTaskRequest { id }).await,
                Err(UseCaseError::Forbidden("task:read"))
            ));
        }
    }

    #[tokio::test]
    async fn the_permission_free_path_stays_inside_the_company_and_off_for_a_key() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);
        let joao_elsewhere = shared_kernel::Actor::user(
            None,
            world.joao,
            Uuid::now_v7(),
            false,
            std::collections::BTreeSet::new(),
        );
        let usecase = GetTaskUseCase::new(world.lookups());

        let elsewhere = usecase
            .handle(&joao_elsewhere, GetTaskRequest { id: task.id() })
            .await;
        let key_without_read = usecase
            .handle(
                &crate::application::usecases::fixtures::integration(
                    world.company_id,
                    &["task:update"],
                ),
                GetTaskRequest { id: task.id() },
            )
            .await;
        let key_with_read = usecase
            .handle(
                &crate::application::usecases::fixtures::integration(
                    world.company_id,
                    &["task:read"],
                ),
                GetTaskRequest { id: task.id() },
            )
            .await;

        assert!(matches!(
            elsewhere,
            Err(UseCaseError::Forbidden("task:read"))
        ));
        assert!(matches!(
            key_without_read,
            Err(UseCaseError::Forbidden("task:read"))
        ));
        assert_eq!(key_with_read.unwrap().data.id(), task.id());
    }

    #[tokio::test]
    async fn the_situation_inputs_reach_the_response_unchanged() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task_with(
            &area,
            &[world.joao],
            Some(crate::application::usecases::fixtures::days_from_today(-2)),
            crate::enterprise::value_objects::priority::Priority::High,
        );

        let response = GetTaskUseCase::new(world.lookups())
            .handle(&world.owner(), GetTaskRequest { id: task.id() })
            .await
            .unwrap();

        let reading = response.data.reading(response.labels.today()).unwrap();
        assert_eq!(reading.days_late, Some(2));
        assert_eq!(
            reading.situation,
            crate::enterprise::value_objects::task_situation::TaskSituation::Overdue
        );
    }

    #[tokio::test]
    async fn a_reader_gets_not_found_for_a_task_of_another_company() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);

        assert!(matches!(
            GetTaskUseCase::new(world.lookups())
                .handle(&world.stranger(), GetTaskRequest { id: task.id() })
                .await,
            Err(UseCaseError::NotFound("task"))
        ));
    }
}
