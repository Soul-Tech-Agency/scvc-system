use shared_kernel::{Actor, PageMeta, UseCaseError};

use super::labels_of;
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::page_request;
use crate::enterprise::entities::task::Task;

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
        let user_id = actor.caller().require_user()?;

        let page = page_request(request.page, request.per_page)?;
        let tasks = self
            .lookups
            .tasks
            .list_mine(actor.company_id(), user_id, &page)
            .await?;

        let labels = labels_of(&self.lookups, actor.company_id(), &tasks.items).await?;
        Ok(ListMyTasksResponse {
            data: tasks.items,
            meta: PageMeta::new(&page, tasks.total),
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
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
                tasks: vec![Stored::Changed(done)],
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
