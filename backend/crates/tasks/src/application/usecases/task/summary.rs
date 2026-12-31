use std::collections::BTreeMap;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::enterprise::value_objects::brasilia::{brasilia_date, today};
use crate::enterprise::value_objects::figures::{Figures, TaskFacts};
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::person_ref::PersonRef;

pub struct SummarizeTasksRequest {
    pub month: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskSummary {
    pub month: Month,
    pub total: Figures,
    pub responsibles: Vec<(PersonRef, Figures)>,
    /// `None` is the line of the tasks without an area.
    pub areas: Vec<(Option<Uuid>, Figures)>,
}

pub struct SummarizeTasksResponse {
    pub data: TaskSummary,
    pub labels: Labels,
}

pub struct SummarizeTasksUseCase {
    lookups: Lookups,
}

fn lines(figures: BTreeMap<Option<Uuid>, Figures>) -> Vec<(Option<Uuid>, Figures)> {
    figures
        .into_iter()
        .filter(|(_, figures)| !figures.is_empty())
        .collect()
}

impl SummarizeTasksUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SummarizeTasksRequest,
    ) -> Result<SummarizeTasksResponse, UseCaseError> {
        actor.require("task:read")?;

        let today = today();
        let month = match request.month.as_deref() {
            Some(text) => Month::parse(text)?,
            None => Month::of(today),
        };
        let tasks = self
            .lookups
            .tasks
            .for_month(
                actor.company_id(),
                month.first_day(),
                month.next_first_day(),
            )
            .await?;

        let mut needs = Needs::default();
        for task in &tasks {
            needs.task(task);
        }
        let labels = self
            .lookups
            .labels(actor.company_id(), &needs, today)
            .await?;

        let mut total = Figures::default();
        let mut responsibles: BTreeMap<PersonRef, Figures> = BTreeMap::new();
        let mut areas: BTreeMap<Option<Uuid>, Figures> = BTreeMap::new();
        for task in &tasks {
            let facts = TaskFacts {
                status: task.status(),
                deadline: task.deadline(),
                concluded_on: task.concluded_on(),
                created_on: brasilia_date(task.created_at()),
            };
            total.count(&facts, month, today);
            areas
                .entry(task.area_id())
                .or_default()
                .count(&facts, month, today);
            for person in labels.normalized_all(task.responsibles()) {
                responsibles
                    .entry(person)
                    .or_default()
                    .count(&facts, month, today);
            }
        }

        let mut responsibles: Vec<(PersonRef, Figures)> = responsibles
            .into_iter()
            .filter(|(_, figures)| !figures.is_empty())
            .collect();
        responsibles.sort_by_key(|(person, _)| {
            let name = labels.responsible(*person).name;
            (
                name.is_none(),
                name.map(|name| name.to_lowercase()),
                *person,
            )
        });
        let mut areas = lines(areas);
        areas.sort_by_key(|(id, _)| {
            let area = id.and_then(|id| labels.area(id));
            (
                id.is_none(),
                area.map(|area| area.name().to_lowercase()),
                *id,
            )
        });

        Ok(SummarizeTasksResponse {
            data: TaskSummary {
                month,
                total,
                responsibles,
                areas,
            },
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, NaiveDate};
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
    use crate::application::usecases::fixtures::{World, days_from_today};
    use crate::enterprise::entities::task::{Task, TaskRecord};
    use crate::enterprise::value_objects::person_ref::PersonRef;
    use crate::enterprise::value_objects::priority::Priority;
    use crate::enterprise::value_objects::task_origin::TaskOrigin;
    use crate::enterprise::value_objects::task_status::TaskStatus;

    fn request() -> SummarizeTasksRequest {
        SummarizeTasksRequest { month: None }
    }

    #[tokio::test]
    async fn a_task_of_two_responsibles_counts_once_in_each_line_and_once_in_the_total() {
        let world = World::new();
        let area = world.area("Silos e Armazenagem");
        world.task_with(
            &area,
            &[world.joao, world.pedro],
            Some(days_from_today(-1)),
            Priority::High,
        );
        world.task_with(
            &area,
            &[world.joao],
            Some(days_from_today(0)),
            Priority::High,
        );

        let response = SummarizeTasksUseCase::new(world.lookups())
            .handle(&world.member(world.ana, &["task:read"]), request())
            .await
            .unwrap();

        let summary = response.data;
        assert_eq!(summary.month, Month::of(today()));
        assert_eq!(
            (
                summary.total.open,
                summary.total.overdue,
                summary.total.due_today
            ),
            (2, 1, 1)
        );
        assert_eq!(summary.total.created_in_month, 2);
        let lines: Vec<(Uuid, i64)> = summary
            .responsibles
            .iter()
            .filter_map(|(person, figures)| Some((person.user_id()?, figures.open)))
            .collect();
        assert_eq!(lines, [(world.joao, 2), (world.pedro, 1)]);
        assert_eq!(summary.areas, [(Some(area.id()), summary.total)]);
    }

    #[tokio::test]
    async fn a_canceled_task_leaves_the_open_counts_and_the_on_time_share() {
        let world = World::new();
        let area = world.area("Geral");
        let mut canceled = world.task_with(
            &area,
            &[world.joao],
            Some(days_from_today(-1)),
            Priority::Low,
        );
        canceled
            .change_status(TaskStatus::Canceled, None, Some("Duplicada"), today())
            .unwrap();
        world
            .store
            .commit(Changes {
                tasks: vec![canceled],
                ..Changes::default()
            })
            .await
            .unwrap();

        let summary = SummarizeTasksUseCase::new(world.lookups())
            .handle(&world.owner(), request())
            .await
            .unwrap()
            .data;

        assert_eq!(summary.total.open, 0);
        assert_eq!(summary.total.overdue, 0);
        assert_eq!(summary.total.on_time_percent(), None);
        assert_eq!(summary.total.created_in_month, 1);
    }

    #[tokio::test]
    async fn a_malformed_month_is_invalid_and_task_read_is_needed() {
        let world = World::new();
        let usecase = SummarizeTasksUseCase::new(world.lookups());

        assert!(matches!(
            usecase
                .handle(
                    &world.owner(),
                    SummarizeTasksRequest {
                        month: Some("10/2026".to_string())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "month",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&world.member(world.joao, &["task:create"]), request())
                .await,
            Err(UseCaseError::Forbidden("task:read"))
        ));
    }

    fn recorded(
        world: &World,
        area: &crate::enterprise::entities::area::Area,
        responsibles: &[Uuid],
        created_at: &str,
        deadline: Option<NaiveDate>,
        concluded_on: Option<NaiveDate>,
    ) -> Task {
        let task = Task::restore(TaskRecord {
            id: Uuid::now_v7(),
            company_id: world.company_id,
            number: world.store.tasks().len() as i64 + 1,
            title: "Trocar lâmpada".to_string(),
            description: None,
            notes: None,
            area_id: Some(area.id()),
            sector_id: None,
            requester_id: world.ana,
            responsibles: PersonRef::members(responsibles),
            priority: Priority::Medium,
            deadline,
            status: if concluded_on.is_some() {
                TaskStatus::Done
            } else {
                TaskStatus::ToDo
            },
            concluded_on,
            cancel_reason: None,
            origin: TaskOrigin::Manual,
            version: 0,
            created_at: DateTime::parse_from_rfc3339(created_at).unwrap().to_utc(),
        })
        .unwrap();
        world.store.add_task(task.clone());
        task
    }

    fn october(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, day).unwrap()
    }

    #[tokio::test]
    async fn ac6_ten_created_eight_concluded_five_of_six_with_deadline_on_time_give_83_percent() {
        let world = World::new();
        let area = world.area("Silos e Armazenagem");
        let created = "2026-10-05T15:00:00Z";
        for index in 0..5 {
            let responsibles: &[Uuid] = if index == 0 {
                &[world.joao, world.pedro]
            } else {
                &[world.joao]
            };
            recorded(
                &world,
                &area,
                responsibles,
                created,
                Some(october(20)),
                Some(october(10)),
            );
        }
        recorded(
            &world,
            &area,
            &[world.pedro],
            created,
            Some(october(2)),
            Some(october(10)),
        );
        for _ in 0..2 {
            recorded(
                &world,
                &area,
                &[world.joao],
                created,
                None,
                Some(october(11)),
            );
        }
        for _ in 0..2 {
            recorded(&world, &area, &[world.pedro], created, None, None);
        }

        let response = SummarizeTasksUseCase::new(world.lookups())
            .handle(
                &world.member(world.ana, &["task:read"]),
                SummarizeTasksRequest {
                    month: Some("2026-10".to_string()),
                },
            )
            .await
            .unwrap();

        let summary = response.data;
        assert_eq!(summary.total.created_in_month, 10);
        assert_eq!(summary.total.concluded_in_month, 8);
        assert_eq!(summary.total.on_time_percent(), Some(83));
        assert_eq!(summary.total.open, 2);
        let line = |user: Uuid| {
            summary
                .responsibles
                .iter()
                .find(|(person, _)| person.user_id() == Some(user))
                .map(|(_, figures)| *figures)
                .unwrap()
        };
        assert_eq!(line(world.joao).created_in_month, 7);
        assert_eq!(line(world.joao).concluded_in_month, 7);
        assert_eq!(line(world.joao).on_time_percent(), Some(100));
        assert_eq!(line(world.pedro).created_in_month, 4);
        assert_eq!(line(world.pedro).concluded_in_month, 2);
        assert_eq!(line(world.pedro).on_time_percent(), Some(50));
        assert_eq!(summary.areas, [(Some(area.id()), summary.total)]);
    }

    #[tokio::test]
    async fn a_task_created_at_23_30_in_brasilia_on_the_last_day_counts_for_that_month() {
        let world = World::new();
        let area = world.area("Geral");
        recorded(
            &world,
            &area,
            &[world.joao],
            "2026-11-01T02:30:00Z",
            None,
            None,
        );
        recorded(
            &world,
            &area,
            &[world.joao],
            "2026-10-01T03:00:00Z",
            None,
            None,
        );
        recorded(
            &world,
            &area,
            &[world.joao],
            "2026-10-01T02:59:00Z",
            None,
            None,
        );
        let usecase = SummarizeTasksUseCase::new(world.lookups());
        let month = |text: &str| SummarizeTasksRequest {
            month: Some(text.to_string()),
        };

        let september = usecase
            .handle(&world.owner(), month("2026-09"))
            .await
            .unwrap();
        let october = usecase
            .handle(&world.owner(), month("2026-10"))
            .await
            .unwrap();
        let november = usecase
            .handle(&world.owner(), month("2026-11"))
            .await
            .unwrap();

        assert_eq!(september.data.total.created_in_month, 1);
        assert_eq!(october.data.total.created_in_month, 2);
        assert_eq!(november.data.total.created_in_month, 0);
    }

    #[tokio::test]
    async fn a_conclusion_on_the_first_or_last_day_belongs_to_the_month_and_the_next_day_does_not()
    {
        let world = World::new();
        let area = world.area("Geral");
        let created = "2026-08-05T15:00:00Z";
        for day in [
            NaiveDate::from_ymd_opt(2026, 9, 30).unwrap(),
            october(1),
            october(31),
            NaiveDate::from_ymd_opt(2026, 11, 1).unwrap(),
        ] {
            recorded(&world, &area, &[world.joao], created, Some(day), Some(day));
        }

        let october_summary = SummarizeTasksUseCase::new(world.lookups())
            .handle(
                &world.owner(),
                SummarizeTasksRequest {
                    month: Some("2026-10".to_string()),
                },
            )
            .await
            .unwrap();

        assert_eq!(october_summary.data.total.concluded_in_month, 2);
        assert_eq!(october_summary.data.total.on_time_percent(), Some(100));
        assert_eq!(october_summary.data.total.created_in_month, 0);
    }

    #[tokio::test]
    async fn a_removed_area_and_a_member_who_left_stay_in_the_lines_while_they_have_tasks() {
        let world = World::new();
        let area = world.area("Antiga");
        world.task(&area, &[world.pedro]);
        let mut removed = area.clone();
        removed.remove(chrono::Utc::now());
        world
            .store
            .commit(Changes {
                areas: vec![Stored::Changed(removed)],
                ..Changes::default()
            })
            .await
            .unwrap();
        world.members.leave(world.company_id, world.pedro);

        let response = SummarizeTasksUseCase::new(world.lookups())
            .handle(&world.owner(), request())
            .await
            .unwrap();

        assert_eq!(response.data.areas.len(), 1);
        assert!(response.labels.area(area.id()).unwrap().is_removed());
        assert_eq!(response.data.responsibles.len(), 1);
        assert!(!response.labels.person(world.pedro).member);
        assert_eq!(
            response.labels.person(world.pedro).name.as_deref(),
            Some("Pedro")
        );
    }

    #[tokio::test]
    async fn the_lines_come_by_name_and_another_companys_tasks_never_count() {
        let world = World::new();
        let silos = world.area("Silos");
        let balanca = world.area("Balança");
        world.task(&silos, &[world.pedro, world.joao]);
        world.task(&balanca, &[world.joao]);
        let elsewhere = World::new();
        let other_area = elsewhere.area("Geral");
        elsewhere.task(&other_area, &[elsewhere.joao]);
        world.store.add_task(elsewhere.store.tasks()[0].clone());

        let response = SummarizeTasksUseCase::new(world.lookups())
            .handle(&world.owner(), request())
            .await
            .unwrap();

        let people: Vec<Uuid> = response
            .data
            .responsibles
            .iter()
            .filter_map(|(person, _)| person.user_id())
            .collect();
        let areas: Vec<Option<Uuid>> = response.data.areas.iter().map(|(id, _)| *id).collect();
        assert_eq!(people, [world.joao, world.pedro]);
        assert_eq!(areas, [Some(balanca.id()), Some(silos.id())]);
        assert_eq!(response.data.total.open, 2);
    }

    #[tokio::test]
    async fn another_month_counts_only_the_open_tasks_as_of_now() {
        let world = World::new();
        let area = world.area("Geral");
        world.task(&area, &[world.joao]);

        let summary = SummarizeTasksUseCase::new(world.lookups())
            .handle(
                &world.owner(),
                SummarizeTasksRequest {
                    month: Some("2020-01".to_string()),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(summary.total.open, 1);
        assert_eq!(summary.total.created_in_month, 0);
    }
}
