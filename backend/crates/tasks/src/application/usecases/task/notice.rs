use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::task_repository::TaskNotice;
use crate::application::usecases::labels::Lookups;
use crate::application::usecases::responsibles;
use crate::enterprise::value_objects::brasilia::today;

pub struct GetTaskNoticeRequest;

pub struct GetTaskNoticeResponse {
    pub data: TaskNotice,
}

pub struct GetTaskNoticeUseCase {
    lookups: Lookups,
}

impl GetTaskNoticeUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GetTaskNoticeRequest,
    ) -> Result<GetTaskNoticeResponse, UseCaseError> {
        actor.caller().require_user()?;

        let today = today();
        let me = responsibles::me(&self.lookups, actor, today)
            .await?
            .ok_or(UseCaseError::Forbidden("user"))?;
        let data = self
            .lookups
            .tasks
            .notice(actor.company_id(), &me, today)
            .await?;
        Ok(GetTaskNoticeResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today, integration};
    use crate::application::usecases::task::change_status::{
        ChangeTaskStatusRequest, ChangeTaskStatusUseCase,
    };
    use crate::application::usecases::task::update::{UpdateTaskRequest, UpdateTaskUseCase};
    use crate::enterprise::value_objects::priority::Priority;
    use crate::enterprise::value_objects::task_status::TaskStatus;

    async fn notice(world: &World, user_id: Uuid) -> TaskNotice {
        GetTaskNoticeUseCase::new(world.lookups())
            .handle(&world.member(user_id, &[]), GetTaskNoticeRequest)
            .await
            .unwrap()
            .data
    }

    fn change(id: Uuid) -> UpdateTaskRequest {
        UpdateTaskRequest {
            id,
            title: None,
            description: None,
            notes: None,
            area_id: None,
            sector_id: None,
            requester_id: None,
            responsibles: None,
            responsible_ids: None,
            priority: None,
            deadline: None,
        }
    }

    #[tokio::test]
    async fn counts_a_new_and_late_task_once_until_it_is_concluded_or_its_deadline_changes() {
        let world = World::new();
        let area = world.area("Geral");
        let due = |days| Some(days_from_today(days));
        let late = world.task_with(&area, &[world.pedro], due(-2), Priority::Low);
        let today = world.task_with(&area, &[world.joao], due(0), Priority::Low);
        world.task_with(&area, &[world.joao], due(1), Priority::Low);
        world.task_with(&area, &[world.joao], None, Priority::Low);
        world.task_with(&area, &[world.pedro], due(-1), Priority::Low);
        let update = UpdateTaskUseCase::new(world.lookups(), world.store.clone());
        update
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    responsible_ids: Some(vec![world.joao]),
                    ..change(late.id())
                },
            )
            .await
            .unwrap();

        let before = notice(&world, world.joao).await;
        ChangeTaskStatusUseCase::new(world.lookups(), world.store.clone())
            .handle(
                &world.owner(),
                ChangeTaskStatusRequest {
                    id: late.id(),
                    status: TaskStatus::Done,
                    concluded_on: None,
                    reason: None,
                },
            )
            .await
            .unwrap();
        let concluded = notice(&world, world.joao).await;
        update
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    deadline: Some(due(5)),
                    ..change(today.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(
            before,
            TaskNotice {
                new: 1,
                due_today: 1,
                overdue: 1,
                total: 2
            }
        );
        assert_eq!(
            concluded,
            TaskNotice {
                due_today: 1,
                total: 1,
                ..TaskNotice::default()
            }
        );
        assert_eq!(notice(&world, world.joao).await, TaskNotice::default());
    }

    #[tokio::test]
    async fn another_company_counts_nothing_and_an_integration_key_is_refused() {
        let world = World::new();
        let area = world.area("Geral");
        world.task_with(
            &area,
            &[world.ana],
            Some(days_from_today(-1)),
            Priority::Low,
        );
        let usecase = GetTaskNoticeUseCase::new(world.lookups());

        let elsewhere = usecase
            .handle(&world.stranger(), GetTaskNoticeRequest)
            .await
            .unwrap();
        let key = usecase
            .handle(
                &integration(world.company_id, &["task:read"]),
                GetTaskNoticeRequest,
            )
            .await;

        assert_eq!(elsewhere.data, TaskNotice::default());
        assert!(matches!(key, Err(UseCaseError::Forbidden(_))));
    }
}
