use std::collections::BTreeMap;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::enterprise::value_objects::brasilia::{brasilia_date, today};
use crate::enterprise::value_objects::figures::{Figures, TaskFacts};
use crate::enterprise::value_objects::month::Month;

pub struct SummarizeTasksRequest {
    pub month: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskSummary {
    pub month: Month,
    pub total: Figures,
    pub responsibles: Vec<(Uuid, Figures)>,
    pub areas: Vec<(Uuid, Figures)>,
}

pub struct SummarizeTasksResponse {
    pub data: TaskSummary,
    pub labels: Labels,
}

pub struct SummarizeTasksUseCase {
    lookups: Lookups,
}

fn lines(figures: BTreeMap<Uuid, Figures>) -> Vec<(Uuid, Figures)> {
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

        let mut total = Figures::default();
        let mut responsibles: BTreeMap<Uuid, Figures> = BTreeMap::new();
        let mut areas: BTreeMap<Uuid, Figures> = BTreeMap::new();
        let mut needs = Needs::default();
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
            needs.area(task.area_id());
            for responsible in task.responsible_ids() {
                responsibles
                    .entry(*responsible)
                    .or_default()
                    .count(&facts, month, today);
                needs.person(*responsible);
            }
        }

        let labels = self
            .lookups
            .labels(actor.company_id(), &needs, today)
            .await?;
        let mut responsibles = lines(responsibles);
        responsibles.sort_by_key(|(id, _)| {
            let name = labels.person(*id).name;
            (name.is_none(), name.map(|name| name.to_lowercase()), *id)
        });
        let mut areas = lines(areas);
        areas.sort_by_key(|(id, _)| (labels.area(*id).map(|area| area.name().to_lowercase()), *id));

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
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
    use crate::application::usecases::fixtures::{World, days_from_today};
    use crate::enterprise::value_objects::priority::Priority;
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
            .map(|(id, figures)| (*id, figures.open))
            .collect();
        assert_eq!(lines, [(world.joao, 2), (world.pedro, 1)]);
        assert_eq!(summary.areas, [(area.id(), summary.total)]);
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
                tasks: vec![Stored::Changed(canceled)],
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
