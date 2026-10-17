use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, labels_of, task_state};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::task_status::TaskStatus;

pub struct ChangeTaskStatusRequest {
    pub id: Uuid,
    pub status: TaskStatus,
    pub concluded_on: Option<NaiveDate>,
    pub reason: Option<String>,
}

pub struct ChangeTaskStatusResponse {
    pub data: Task,
    pub labels: Labels,
}

pub struct ChangeTaskStatusUseCase {
    lookups: Lookups,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl ChangeTaskStatusUseCase {
    pub fn new(lookups: Lookups, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
        Self {
            lookups,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ChangeTaskStatusRequest,
    ) -> Result<ChangeTaskStatusResponse, UseCaseError> {
        let company_id = actor.company_id();
        let manager = actor.has("task:update");
        let found = self.lookups.tasks.find(company_id, request.id).await?;
        let before = match (found, actor.user_id()) {
            (Some(task), _) if manager => task,
            (None, _) if manager => return Err(UseCaseError::NotFound("task")),
            (Some(task), Some(user_id)) if task.is_responsible(user_id) => task,
            _ => return Err(UseCaseError::Forbidden("task:update")),
        };
        if !manager && before.needs_manager_for(request.status) {
            return Err(UseCaseError::Forbidden("task:update"));
        }

        let mut task = before.clone();
        let changed = task.change_status(
            request.status,
            request.concluded_on,
            request.reason.as_deref(),
            today(),
        )?;
        if changed {
            let action = ActionPerformed::new(actor, "tasks.task.change_status", "task", task.id())
                .before(task_state(&before))
                .after(task_state(&task))
                .personal_fields(PERSONAL_FIELDS);
            self.unit_of_work
                .commit(Changes {
                    tasks: vec![Stored::Changed(task.clone())],
                    actions: vec![action],
                    ..Changes::default()
                })
                .await?;
        }

        let labels = labels_of(&self.lookups, company_id, std::slice::from_ref(&task)).await?;
        Ok(ChangeTaskStatusResponse { data: task, labels })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today};

    fn usecase(world: &World) -> ChangeTaskStatusUseCase {
        ChangeTaskStatusUseCase::new(world.lookups(), world.store.clone())
    }

    fn to(id: Uuid, status: TaskStatus) -> ChangeTaskStatusRequest {
        ChangeTaskStatusRequest {
            id,
            status,
            concluded_on: None,
            reason: None,
        }
    }

    #[tokio::test]
    async fn the_responsible_starts_and_concludes_his_task_today() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);
        let joao = world.member(world.joao, &[]);

        usecase(&world)
            .handle(&joao, to(task.id(), TaskStatus::InProgress))
            .await
            .unwrap();
        let done = usecase(&world)
            .handle(&joao, to(task.id(), TaskStatus::Done))
            .await
            .unwrap();

        assert_eq!(done.data.status(), TaskStatus::Done);
        assert_eq!(done.data.concluded_on(), Some(today()));
        let actions = world.store.actions();
        assert_eq!(actions.len(), 2);
        assert!(
            actions
                .iter()
                .all(|action| action.action == "tasks.task.change_status")
        );
        assert_eq!(actions[1].after.as_ref().unwrap()["status"], "done");
    }

    #[tokio::test]
    async fn an_earlier_conclusion_is_kept_and_a_future_one_refused() {
        let world = World::new();
        let area = world.area("Geral");
        let first = world.task(&area, &[world.joao]);
        let second = world.task(&area, &[world.joao]);

        let earlier = usecase(&world)
            .handle(
                &world.owner(),
                ChangeTaskStatusRequest {
                    concluded_on: Some(days_from_today(-1)),
                    ..to(first.id(), TaskStatus::Done)
                },
            )
            .await
            .unwrap();
        let future = usecase(&world)
            .handle(
                &world.owner(),
                ChangeTaskStatusRequest {
                    concluded_on: Some(days_from_today(1)),
                    ..to(second.id(), TaskStatus::Done)
                },
            )
            .await;

        assert_eq!(earlier.data.concluded_on(), Some(days_from_today(-1)));
        assert!(matches!(
            future,
            Err(UseCaseError::Domain(DomainError::Invalid { field: "concluded_on", message }))
                if message == "A data de conclusão não pode ser no futuro."
        ));
    }

    #[tokio::test]
    async fn a_manager_cancels_with_a_reason_and_reopens() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);
        let manager = world.member(world.ana, &["task:update"]);

        let without_reason = usecase(&world)
            .handle(&manager, to(task.id(), TaskStatus::Canceled))
            .await;
        let canceled = usecase(&world)
            .handle(
                &manager,
                ChangeTaskStatusRequest {
                    reason: Some("Pedido em duplicidade".to_string()),
                    ..to(task.id(), TaskStatus::Canceled)
                },
            )
            .await
            .unwrap();
        let reopened = usecase(&world)
            .handle(&manager, to(task.id(), TaskStatus::ToDo))
            .await
            .unwrap();

        assert!(matches!(
            without_reason,
            Err(UseCaseError::Domain(DomainError::Invalid { field: "reason", message }))
                if message == "Informe o motivo do cancelamento."
        ));
        assert_eq!(canceled.data.cancel_reason(), Some("Pedido em duplicidade"));
        assert_eq!(reopened.data.cancel_reason(), None);
        assert_eq!(reopened.data.status(), TaskStatus::ToDo);
    }

    #[tokio::test]
    async fn reopening_a_concluded_task_clears_its_date_and_canceling_it_first_is_refused() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);
        usecase(&world)
            .handle(&world.owner(), to(task.id(), TaskStatus::Done))
            .await
            .unwrap();

        let refused = usecase(&world)
            .handle(
                &world.owner(),
                ChangeTaskStatusRequest {
                    reason: Some("Errada".to_string()),
                    ..to(task.id(), TaskStatus::Canceled)
                },
            )
            .await;
        let reopened = usecase(&world)
            .handle(&world.owner(), to(task.id(), TaskStatus::InProgress))
            .await
            .unwrap();

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "task_concluded",
                ..
            }))
        ));
        assert_eq!(reopened.data.concluded_on(), None);
    }

    #[tokio::test]
    async fn the_responsible_neither_cancels_nor_reopens() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);
        let joao = world.member(world.joao, &[]);

        let cancel = usecase(&world)
            .handle(
                &joao,
                ChangeTaskStatusRequest {
                    reason: Some("Não dá".to_string()),
                    ..to(task.id(), TaskStatus::Canceled)
                },
            )
            .await;
        usecase(&world)
            .handle(&joao, to(task.id(), TaskStatus::Done))
            .await
            .unwrap();
        let reopen = usecase(&world)
            .handle(&joao, to(task.id(), TaskStatus::InProgress))
            .await;

        assert!(matches!(
            cancel,
            Err(UseCaseError::Forbidden("task:update"))
        ));
        assert!(matches!(
            reopen,
            Err(UseCaseError::Forbidden("task:update"))
        ));
    }

    #[tokio::test]
    async fn someone_elses_task_or_an_unknown_one_is_forbidden_to_a_member_without_task_update() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.pedro]);
        let joao = world.member(world.joao, &["task:read"]);

        for id in [task.id(), Uuid::now_v7()] {
            assert!(matches!(
                usecase(&world)
                    .handle(&joao, to(id, TaskStatus::InProgress))
                    .await,
                Err(UseCaseError::Forbidden("task:update"))
            ));
        }
        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), to(Uuid::now_v7(), TaskStatus::InProgress))
                .await,
            Err(UseCaseError::NotFound("task"))
        ));
    }

    #[tokio::test]
    async fn the_same_status_records_nothing() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);

        usecase(&world)
            .handle(
                &world.member(world.joao, &[]),
                to(task.id(), TaskStatus::ToDo),
            )
            .await
            .unwrap();

        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);
        usecase(&world)
            .handle(&world.owner(), to(task.id(), TaskStatus::InProgress))
            .await
            .unwrap();
        let mut stale = task.clone();
        stale
            .change_status(TaskStatus::Done, None, None, today())
            .unwrap();

        assert!(matches!(
            world
                .store
                .commit(Changes {
                    tasks: vec![Stored::Changed(stale)],
                    ..Changes::default()
                })
                .await,
            Err(shared_kernel::RepositoryError::Conflict(_))
        ));
    }
}
