use shared_kernel::{Actor, PageMeta, UseCaseError};

use super::labels_of;
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::page_request;
use crate::application::usecases::responsibles;
use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::brasilia::today;

pub struct ListMyTasksRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListMyTasksResponse {
    pub data: Vec<Task>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListMyTasksUseCase {
    lookups: Lookups,
}

impl ListMyTasksUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListMyTasksRequest,
    ) -> Result<ListMyTasksResponse, UseCaseError> {
        actor.caller().require_user()?;

        let page = page_request(request.page, request.per_page)?;
        let me = responsibles::me(&self.lookups, actor, today())
            .await?
            .ok_or(UseCaseError::Forbidden("user"))?;
        let tasks = self
            .lookups
            .tasks
            .list_mine(actor.company_id(), &me, &page)
            .await?;

        let labels = labels_of(&self.lookups, actor, &tasks.items).await?;
        Ok(ListMyTasksResponse {
            data: tasks.items,
            meta: PageMeta::new(&page, tasks.total),
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::traits::unit_of_work::{Changes, UnitOfWork};
    use crate::application::usecases::fixtures::{World, days_from_today, integration};
    use crate::enterprise::value_objects::brasilia::today;
    use crate::enterprise::value_objects::priority::Priority;
    use crate::enterprise::value_objects::task_status::TaskStatus;

    fn request() -> ListMyTasksRequest {
        ListMyTasksRequest {
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn lists_his_open_tasks_overdue_first_then_due_today_on_schedule_and_without_deadline() {
        let world = World::new();
        let area = world.area("Geral");
        let joao = world.joao;
        let no_deadline = world.task_with(&area, &[joao], None, Priority::High);
        let later = world.task_with(&area, &[joao], Some(days_from_today(5)), Priority::High);
        let tomorrow = world.task_with(&area, &[joao], Some(days_from_today(1)), Priority::Low);
        let today_low = world.task_with(&area, &[joao], Some(days_from_today(0)), Priority::Low);
        let today_high = world.task_with(&area, &[joao], Some(days_from_today(0)), Priority::High);
        let late_one = world.task_with(&area, &[joao], Some(days_from_today(-1)), Priority::High);
        let late_three = world.task_with(&area, &[joao], Some(days_from_today(-3)), Priority::Low);
        world.task_with(
            &area,
            &[world.pedro],
            Some(days_from_today(-9)),
            Priority::High,
        );
        let mut done = world.task_with(&area, &[joao], Some(days_from_today(-9)), Priority::High);
        done.change_status(TaskStatus::Done, None, None, today())
            .unwrap();
        world
            .store
            .commit(Changes {
                tasks: vec![done],
                ..Changes::default()
            })
            .await
            .unwrap();

        let response = ListMyTasksUseCase::new(world.lookups())
            .handle(&world.member(joao, &[]), request())
            .await
            .unwrap();

        let ids: Vec<_> = response.data.iter().map(Task::id).collect();
        assert_eq!(
            ids,
            [
                late_three.id(),
                late_one.id(),
                today_high.id(),
                today_low.id(),
                tomorrow.id(),
                later.id(),
                no_deadline.id(),
            ]
        );
    }

    #[tokio::test]
    async fn only_the_open_tasks_he_is_among_the_responsibles_of_come_back() {
        let world = World::new();
        let area = world.area("Geral");
        let started = world.task(&area, &[world.pedro, world.joao]);
        let mut in_progress = started.clone();
        in_progress
            .change_status(TaskStatus::InProgress, None, None, today())
            .unwrap();
        let mut canceled = world.task(&area, &[world.joao]);
        canceled
            .change_status(TaskStatus::Canceled, None, Some("Duplicada"), today())
            .unwrap();
        world.task(&area, &[world.pedro]);
        world
            .store
            .commit(Changes {
                tasks: vec![in_progress, canceled],
                ..Changes::default()
            })
            .await
            .unwrap();

        let response = ListMyTasksUseCase::new(world.lookups())
            .handle(&world.member(world.joao, &[]), request())
            .await
            .unwrap();

        let ids: Vec<_> = response.data.iter().map(Task::id).collect();
        assert_eq!(ids, [started.id()]);
        assert_eq!(response.meta.total, 1);
        assert_eq!(
            response.data[0].responsible_ids(),
            [world.pedro, world.joao]
        );
    }

    #[tokio::test]
    async fn the_same_person_in_another_company_sees_only_that_companys_tasks() {
        let world = World::new();
        let area = world.area("Geral");
        world.task(&area, &[world.joao]);
        let elsewhere = Actor::user(
            None,
            world.joao,
            Uuid::now_v7(),
            false,
            std::collections::BTreeSet::new(),
        );

        let response = ListMyTasksUseCase::new(world.lookups())
            .handle(&elsewhere, request())
            .await
            .unwrap();

        assert!(response.data.is_empty());
        assert_eq!(response.meta.total, 0);
    }

    #[tokio::test]
    async fn pages_follow_the_order_and_the_bounds_are_checked() {
        let world = World::new();
        let area = world.area("Geral");
        let first = world.task_with(
            &area,
            &[world.joao],
            Some(days_from_today(1)),
            Priority::Low,
        );
        let second = world.task_with(
            &area,
            &[world.joao],
            Some(days_from_today(2)),
            Priority::Low,
        );
        let usecase = ListMyTasksUseCase::new(world.lookups());
        let joao = world.member(world.joao, &[]);

        let page_two = usecase
            .handle(
                &joao,
                ListMyTasksRequest {
                    page: Some(2),
                    per_page: Some(1),
                },
            )
            .await
            .unwrap();
        let too_many = usecase
            .handle(
                &joao,
                ListMyTasksRequest {
                    page: None,
                    per_page: Some(101),
                },
            )
            .await;
        let zero_page = usecase
            .handle(
                &joao,
                ListMyTasksRequest {
                    page: Some(0),
                    per_page: None,
                },
            )
            .await;

        assert_eq!(page_two.data[0].id(), second.id());
        assert_eq!(page_two.meta.total, 2);
        assert_ne!(page_two.data[0].id(), first.id());
        assert!(matches!(
            too_many,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "per_page",
                ..
            }))
        ));
        assert!(matches!(
            zero_page,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "page",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn an_integration_key_has_no_tasks_of_its_own() {
        let world = World::new();

        assert!(matches!(
            ListMyTasksUseCase::new(world.lookups())
                .handle(&integration(world.company_id, &["task:read"]), request())
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
