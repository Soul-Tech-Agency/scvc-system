use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::labels_of;
use crate::application::repositories::traits::task_repository::TaskFilter;
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::page_request;
use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::priority::Priority;
use crate::enterprise::value_objects::task_situation::TaskSituation;
use crate::enterprise::value_objects::task_status::TaskStatus;
use crate::enterprise::value_objects::text::SEARCH;

pub struct ListTasksRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub statuses: Vec<TaskStatus>,
    pub situation: Option<TaskSituation>,
    pub area_id: Option<Uuid>,
    pub sector_id: Option<Uuid>,
    pub responsible_id: Option<Uuid>,
    pub requester_id: Option<Uuid>,
    pub priority: Option<Priority>,
    pub former_responsible: bool,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub search: Option<String>,
}

pub struct ListTasksResponse {
    pub data: Vec<Task>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListTasksUseCase {
    lookups: Lookups,
}

impl ListTasksUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListTasksRequest,
    ) -> Result<ListTasksResponse, UseCaseError> {
        actor.require("task:read")?;

        let company_id = actor.company_id();
        let page = page_request(request.page, request.per_page)?;
        let any_responsible_of = if request.former_responsible {
            let responsibles = self.lookups.tasks.responsible_ids(company_id).await?;
            let members = self
                .lookups
                .members
                .members(company_id, &responsibles)
                .await?;
            Some(
                responsibles
                    .into_iter()
                    .filter(|id| !members.contains(id))
                    .collect(),
            )
        } else {
            None
        };
        let filter = TaskFilter {
            statuses: request.statuses,
            situation: request.situation,
            area_id: request.area_id,
            sector_id: request.sector_id,
            responsible_id: request.responsible_id,
            requester_id: request.requester_id,
            priority: request.priority,
            any_responsible_of,
            created_from: request.from,
            created_to: request.to,
            search: SEARCH.optional(request.search.as_deref())?,
            ..TaskFilter::on(today())
        };

        let tasks = self.lookups.tasks.list(company_id, &filter, &page).await?;

        let labels = labels_of(&self.lookups, company_id, &tasks.items).await?;
        Ok(ListTasksResponse {
            data: tasks.items,
            meta: PageMeta::new(&page, tasks.total),
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today};

    fn request() -> ListTasksRequest {
        ListTasksRequest {
            page: None,
            per_page: None,
            statuses: Vec::new(),
            situation: None,
            area_id: None,
            sector_id: None,
            responsible_id: None,
            requester_id: None,
            priority: None,
            former_responsible: false,
            from: None,
            to: None,
            search: None,
        }
    }

    fn numbers(response: &ListTasksResponse) -> Vec<i64> {
        response.data.iter().map(Task::number).collect()
    }

    #[tokio::test]
    async fn lists_the_companys_tasks_by_number_descending() {
        let world = World::new();
        let area = world.area("Geral");
        world.task(&area, &[world.joao]);
        world.task(&area, &[world.pedro]);
        let elsewhere = World::new();
        let other_area = elsewhere.area("Geral");
        elsewhere.task(&other_area, &[elsewhere.joao]);

        let response = ListTasksUseCase::new(world.lookups())
            .handle(&world.member(world.ana, &["task:read"]), request())
            .await
            .unwrap();

        assert_eq!(numbers(&response), [2, 1]);
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn former_responsible_lists_the_tasks_of_a_member_who_left() {
        let world = World::new();
        let area = world.area("Geral");
        world.task(&area, &[world.joao]);
        world.task(&area, &[world.pedro, world.joao]);
        world.members.leave(world.company_id, world.pedro);
        let usecase = ListTasksUseCase::new(world.lookups());

        let former = usecase
            .handle(
                &world.owner(),
                ListTasksRequest {
                    former_responsible: true,
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(numbers(&former), [2]);
        assert!(!former.labels.person(world.pedro).member);
    }

    #[tokio::test]
    async fn filters_by_situation_responsible_and_search() {
        let world = World::new();
        let area = world.area("Geral");
        world.task_with(
            &area,
            &[world.joao],
            Some(days_from_today(-2)),
            Priority::Low,
        );
        world.task_with(
            &area,
            &[world.pedro],
            Some(days_from_today(0)),
            Priority::Low,
        );
        let usecase = ListTasksUseCase::new(world.lookups());

        let overdue = usecase
            .handle(
                &world.owner(),
                ListTasksRequest {
                    situation: Some(TaskSituation::Overdue),
                    ..request()
                },
            )
            .await
            .unwrap();
        let pedros = usecase
            .handle(
                &world.owner(),
                ListTasksRequest {
                    responsible_id: Some(world.pedro),
                    ..request()
                },
            )
            .await
            .unwrap();
        let by_number = usecase
            .handle(
                &world.owner(),
                ListTasksRequest {
                    search: Some("1".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(numbers(&overdue), [1]);
        assert_eq!(numbers(&pedros), [2]);
        assert_eq!(numbers(&by_number), [1]);
    }

    #[tokio::test]
    async fn needs_task_read_even_for_a_responsible() {
        let world = World::new();
        let area = world.area("Geral");
        world.task(&area, &[world.joao]);

        assert!(matches!(
            ListTasksUseCase::new(world.lookups())
                .handle(&world.member(world.joao, &["task:update"]), request())
                .await,
            Err(UseCaseError::Forbidden("task:read"))
        ));
    }
}
