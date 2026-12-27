use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::labels_of;
use crate::application::repositories::traits::task_repository::TaskFilter;
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::page_request;
use crate::application::usecases::responsibles;
use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::person_ref::PersonRef;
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
    pub without_area: bool,
    pub sector_id: Option<Uuid>,
    pub responsible_id: Option<Uuid>,
    pub responsible_employee: bool,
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
        let today = today();
        let page = page_request(request.page, request.per_page)?;
        let any_responsible_of = if request.former_responsible {
            let named = self.lookups.tasks.responsibles(company_id).await?;
            let user_ids: Vec<Uuid> = named.iter().filter_map(|p| p.user_id()).collect();
            let members = self.lookups.members.members(company_id, &user_ids).await?;
            let current: std::collections::HashSet<Uuid> = self
                .lookups
                .employees
                .current(company_id, today)
                .await?
                .into_iter()
                .map(|employee| employee.partner_id)
                .collect();
            Some(
                named
                    .into_iter()
                    .filter(|person| match person {
                        PersonRef::Member(id) => !members.contains(id),
                        PersonRef::Employee(id) => !current.contains(id),
                    })
                    .collect(),
            )
        } else {
            None
        };
        let responsible_of = match request.responsible_id {
            Some(id) => Some(
                responsibles::same_person(
                    &self.lookups,
                    company_id,
                    id,
                    request.responsible_employee,
                    today,
                )
                .await?,
            ),
            None => None,
        };
        let filter = TaskFilter {
            statuses: request.statuses,
            situation: request.situation,
            area_id: request.area_id,
            without_area: request.without_area,
            sector_id: request.sector_id,
            responsible_of,
            requester_id: request.requester_id,
            priority: request.priority,
            any_responsible_of,
            created_from: request.from,
            created_to: request.to,
            search: SEARCH.optional(request.search.as_deref())?,
            ..TaskFilter::on(today)
        };

        let tasks = self.lookups.tasks.list(company_id, &filter, &page).await?;

        let labels = labels_of(&self.lookups, actor, &tasks.items).await?;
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
    use crate::application::repositories::traits::unit_of_work::{Changes, UnitOfWork};
    use crate::application::usecases::fixtures::{World, days_from_today, integration};

    fn request() -> ListTasksRequest {
        ListTasksRequest {
            page: None,
            per_page: None,
            statuses: Vec::new(),
            situation: None,
            area_id: None,
            without_area: false,
            sector_id: None,
            responsible_id: None,
            responsible_employee: false,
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
    async fn former_responsible_lists_nothing_when_everyone_is_still_a_member() {
        let world = World::new();
        let area = world.area("Geral");
        world.task(&area, &[world.joao]);
        world.task(&area, &[world.pedro, world.joao]);

        let response = ListTasksUseCase::new(world.lookups())
            .handle(
                &world.owner(),
                ListTasksRequest {
                    former_responsible: true,
                    ..request()
                },
            )
            .await
            .unwrap();

        assert!(response.data.is_empty());
        assert_eq!(response.meta.total, 0);
    }

    #[tokio::test]
    async fn filters_by_status_priority_area_sector_requester_and_the_created_day() {
        let world = World::new();
        let geral = world.area("Geral");
        let barracao = world.area("Barracão");
        let oficina = world.sector(&barracao, "Oficina", 7, &[]);
        world.task_with(&geral, &[world.joao], None, Priority::Low);
        world.task_with(&barracao, &[world.joao], None, Priority::High);
        let mut in_oficina = world.task_with(&barracao, &[world.pedro], None, Priority::Medium);
        in_oficina
            .place(Some(barracao.id()), Some(oficina.id()))
            .unwrap();
        in_oficina
            .change_status(TaskStatus::InProgress, None, None, today())
            .unwrap();
        world
            .store
            .commit(Changes {
                tasks: vec![in_oficina],
                ..Changes::default()
            })
            .await
            .unwrap();
        let usecase = ListTasksUseCase::new(world.lookups());
        let owner = world.owner();
        let listed = |request: ListTasksRequest| {
            let usecase = &usecase;
            let owner = &owner;
            async move { numbers(&usecase.handle(owner, request).await.unwrap()) }
        };

        assert_eq!(
            listed(ListTasksRequest {
                priority: Some(Priority::High),
                ..request()
            })
            .await,
            [2]
        );
        assert_eq!(
            listed(ListTasksRequest {
                area_id: Some(barracao.id()),
                ..request()
            })
            .await,
            [3, 2]
        );
        assert_eq!(
            listed(ListTasksRequest {
                sector_id: Some(oficina.id()),
                ..request()
            })
            .await,
            [3]
        );
        assert_eq!(
            listed(ListTasksRequest {
                statuses: vec![TaskStatus::InProgress],
                ..request()
            })
            .await,
            [3]
        );
        assert_eq!(
            listed(ListTasksRequest {
                requester_id: Some(world.ana),
                ..request()
            })
            .await,
            [3, 2, 1]
        );
        assert!(
            listed(ListTasksRequest {
                requester_id: Some(world.joao),
                ..request()
            })
            .await
            .is_empty()
        );
        assert_eq!(
            listed(ListTasksRequest {
                from: Some(today()),
                to: Some(today()),
                ..request()
            })
            .await,
            [3, 2, 1]
        );
        assert!(
            listed(ListTasksRequest {
                from: Some(days_from_today(1)),
                ..request()
            })
            .await
            .is_empty()
        );
        assert!(
            listed(ListTasksRequest {
                to: Some(days_from_today(-1)),
                ..request()
            })
            .await
            .is_empty()
        );
    }

    #[tokio::test]
    async fn search_matches_a_part_of_the_title_without_case_or_the_number_and_a_blank_one_is_ignored()
     {
        let world = World::new();
        let area = world.area("Geral");
        let first = world.task(&area, &[world.joao]);
        let usecase = ListTasksUseCase::new(world.lookups());
        let search = |text: &str| ListTasksRequest {
            search: Some(text.to_string()),
            ..request()
        };

        let by_title = usecase
            .handle(&world.owner(), search("LÂMPADA"))
            .await
            .unwrap();
        let by_number = usecase
            .handle(&world.owner(), search(&first.number().to_string()))
            .await
            .unwrap();
        let blank = usecase.handle(&world.owner(), search("   ")).await.unwrap();
        let nothing = usecase
            .handle(&world.owner(), search("pneu"))
            .await
            .unwrap();
        let too_long = usecase
            .handle(&world.owner(), search(&"a".repeat(201)))
            .await;

        assert_eq!(numbers(&by_title), [1]);
        assert_eq!(numbers(&by_number), [1]);
        assert_eq!(numbers(&blank), [1]);
        assert!(nothing.data.is_empty());
        assert!(matches!(
            too_long,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "search",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_page_bounds_are_checked_and_a_page_past_the_end_is_empty_with_the_total() {
        let world = World::new();
        let area = world.area("Geral");
        for _ in 0..3 {
            world.task(&area, &[world.joao]);
        }
        let usecase = ListTasksUseCase::new(world.lookups());
        let owner = world.owner();
        let paged = |page: Option<u32>, per_page: Option<u32>| ListTasksRequest {
            page,
            per_page,
            ..request()
        };

        let second = usecase
            .handle(&owner, paged(Some(2), Some(2)))
            .await
            .unwrap();
        let past_the_end = usecase
            .handle(&owner, paged(Some(9), Some(2)))
            .await
            .unwrap();
        let zero_page = usecase.handle(&owner, paged(Some(0), None)).await;
        let zero_size = usecase.handle(&owner, paged(None, Some(0))).await;
        let huge = usecase.handle(&owner, paged(None, Some(101))).await;
        let largest = usecase.handle(&owner, paged(None, Some(100))).await;

        assert_eq!(numbers(&second), [1]);
        assert_eq!(second.meta.total, 3);
        assert!(past_the_end.data.is_empty());
        assert_eq!(past_the_end.meta.total, 3);
        for refused in [zero_page, zero_size, huge] {
            assert!(matches!(
                refused,
                Err(UseCaseError::Domain(
                    shared_kernel::DomainError::Invalid { .. }
                ))
            ));
        }
        assert!(largest.is_ok());
    }

    #[tokio::test]
    async fn a_key_with_task_read_lists_and_one_without_it_does_not() {
        let world = World::new();
        let area = world.area("Geral");
        world.task(&area, &[world.joao]);
        let usecase = ListTasksUseCase::new(world.lookups());

        let allowed = usecase
            .handle(&integration(world.company_id, &["task:read"]), request())
            .await
            .unwrap();
        let refused = usecase
            .handle(&integration(world.company_id, &["task:create"]), request())
            .await;

        assert_eq!(numbers(&allowed), [1]);
        assert!(matches!(refused, Err(UseCaseError::Forbidden("task:read"))));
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
