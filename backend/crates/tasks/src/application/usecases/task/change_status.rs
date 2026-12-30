use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, labels_of, task_state};
use crate::application::repositories::traits::unit_of_work::{Changes, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::responsibles;
use crate::enterprise::entities::task::Task;
use crate::enterprise::entities::task_event::TaskEvent;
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
        let before = match found {
            Some(task) if manager => task,
            None if manager => return Err(UseCaseError::NotFound("task")),
            Some(task) => match responsibles::me(&self.lookups, actor, today()).await? {
                Some(me) if task.is_responsible(&me) => task,
                _ => return Err(UseCaseError::Forbidden("task:update")),
            },
            None => return Err(UseCaseError::Forbidden("task:update")),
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
            let event = TaskEvent::changed(before.status(), &task, actor.user_id());
            let former = TaskEvent::former_conclusion(&before, &event);
            let action = ActionPerformed::new(actor, "tasks.task.change_status", "task", task.id())
                .before(task_state(&before))
                .after(task_state(&task))
                .personal_fields(PERSONAL_FIELDS);
            self.unit_of_work
                .commit(Changes {
                    tasks: vec![task.clone()],
                    task_events: former.into_iter().chain([event]).collect(),
                    actions: vec![action],
                    ..Changes::default()
                })
                .await?;
        }

        let labels = labels_of(&self.lookups, actor, std::slice::from_ref(&task)).await?;
        Ok(ChangeTaskStatusResponse { data: task, labels })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today, integration};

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

    fn invalid_of(
        result: Result<ChangeTaskStatusResponse, UseCaseError>,
    ) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
            Err(other) => panic!("expected invalid, got {other:?}"),
            Ok(_) => panic!("expected invalid, got a task"),
        }
    }

    #[tokio::test]
    async fn a_canceled_task_is_not_concluded_before_it_is_reopened() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);
        let manager = world.member(world.ana, &["task:update"]);
        usecase(&world)
            .handle(
                &manager,
                ChangeTaskStatusRequest {
                    reason: Some("Duplicada".to_string()),
                    ..to(task.id(), TaskStatus::Canceled)
                },
            )
            .await
            .unwrap();

        let refused = usecase(&world)
            .handle(&manager, to(task.id(), TaskStatus::Done))
            .await;
        let by_the_responsible = usecase(&world)
            .handle(
                &world.member(world.joao, &[]),
                to(task.id(), TaskStatus::Done),
            )
            .await;

        assert_eq!(
            invalid_of(refused),
            (
                "status",
                "Uma tarefa cancelada não pode ser concluída. Reabra a tarefa antes.".to_string()
            )
        );
        assert!(matches!(
            by_the_responsible,
            Err(UseCaseError::Forbidden("task:update"))
        ));
        assert_eq!(
            world.store.task(task.id()).unwrap().status(),
            TaskStatus::Canceled
        );
    }

    #[tokio::test]
    async fn the_responsible_cannot_reopen_a_canceled_task() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);
        usecase(&world)
            .handle(
                &world.owner(),
                ChangeTaskStatusRequest {
                    reason: Some("Duplicada".to_string()),
                    ..to(task.id(), TaskStatus::Canceled)
                },
            )
            .await
            .unwrap();

        for target in [TaskStatus::ToDo, TaskStatus::InProgress] {
            assert!(matches!(
                usecase(&world)
                    .handle(&world.member(world.joao, &[]), to(task.id(), target))
                    .await,
                Err(UseCaseError::Forbidden("task:update"))
            ));
        }
    }

    #[tokio::test]
    async fn a_date_or_reason_for_the_wrong_status_is_invalid_on_its_field_and_writes_nothing() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);
        let joao = world.member(world.joao, &[]);

        let date_for_progress = usecase(&world)
            .handle(
                &joao,
                ChangeTaskStatusRequest {
                    concluded_on: Some(days_from_today(-1)),
                    ..to(task.id(), TaskStatus::InProgress)
                },
            )
            .await;
        let reason_for_done = usecase(&world)
            .handle(
                &joao,
                ChangeTaskStatusRequest {
                    reason: Some("Pronto".to_string()),
                    ..to(task.id(), TaskStatus::Done)
                },
            )
            .await;

        assert_eq!(invalid_of(date_for_progress).0, "concluded_on");
        assert_eq!(invalid_of(reason_for_done).0, "reason");
        assert!(world.store.actions().is_empty());
        assert_eq!(
            world.store.task(task.id()).unwrap().status(),
            TaskStatus::ToDo
        );
    }

    #[tokio::test]
    async fn the_reason_is_limited_to_two_thousand_characters() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);
        let cancel = |reason: String| ChangeTaskStatusRequest {
            reason: Some(reason),
            ..to(task.id(), TaskStatus::Canceled)
        };

        let too_long = usecase(&world)
            .handle(&world.owner(), cancel("a".repeat(10_001)))
            .await;
        let at_the_limit = usecase(&world)
            .handle(&world.owner(), cancel("a".repeat(2_000)))
            .await;

        assert_eq!(invalid_of(too_long).0, "reason");
        assert!(at_the_limit.is_ok());
    }

    #[tokio::test]
    async fn the_audit_keeps_before_and_after_with_the_cancel_reason_as_personal() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);

        usecase(&world)
            .handle(
                &world.member(world.ana, &["task:update"]),
                ChangeTaskStatusRequest {
                    reason: Some("Pedido em duplicidade".to_string()),
                    ..to(task.id(), TaskStatus::Canceled)
                },
            )
            .await
            .unwrap();
        usecase(&world)
            .handle(&world.owner(), to(task.id(), TaskStatus::InProgress))
            .await
            .unwrap();

        let actions = world.store.actions();
        assert_eq!(actions.len(), 2);
        let canceled = &actions[0];
        assert_eq!(canceled.action, "tasks.task.change_status");
        assert_eq!(canceled.entity_id, task.id());
        assert_eq!(canceled.before.as_ref().unwrap()["status"], "to_do");
        assert_eq!(
            canceled.before.as_ref().unwrap()["cancel_reason"],
            Value::Null
        );
        assert_eq!(canceled.after.as_ref().unwrap()["status"], "canceled");
        assert_eq!(
            canceled.after.as_ref().unwrap()["cancel_reason"],
            "Pedido em duplicidade"
        );
        assert!(
            canceled
                .personal_fields
                .contains(&"/cancel_reason".to_string())
        );
        assert!(canceled.subject_ids.is_empty());
        let reopened = &actions[1];
        assert_eq!(reopened.before.as_ref().unwrap()["status"], "canceled");
        assert_eq!(reopened.after.as_ref().unwrap()["status"], "in_progress");
        assert_eq!(
            reopened.after.as_ref().unwrap()["cancel_reason"],
            Value::Null
        );
    }

    #[tokio::test]
    async fn a_task_of_another_company_is_not_found_even_to_its_owner() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);

        assert!(matches!(
            usecase(&world)
                .handle(&world.stranger(), to(task.id(), TaskStatus::InProgress))
                .await,
            Err(UseCaseError::NotFound("task"))
        ));
        assert_eq!(
            world.store.task(task.id()).unwrap().status(),
            TaskStatus::ToDo
        );
    }

    #[tokio::test]
    async fn a_key_with_task_update_moves_any_task_and_one_without_it_none() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);

        let refused = usecase(&world)
            .handle(
                &integration(world.company_id, &["task:read"]),
                to(task.id(), TaskStatus::InProgress),
            )
            .await;
        let moved = usecase(&world)
            .handle(
                &integration(world.company_id, &["task:update"]),
                to(task.id(), TaskStatus::InProgress),
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Forbidden("task:update"))
        ));
        assert_eq!(moved.unwrap().data.status(), TaskStatus::InProgress);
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
                    tasks: vec![stale],
                    ..Changes::default()
                })
                .await,
            Err(shared_kernel::RepositoryError::Conflict(_))
        ));
    }
}
