use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::visible_task;
use crate::application::usecases::labels::Lookups;
use crate::application::usecases::responsibles;
use crate::enterprise::value_objects::brasilia::today;

pub struct MarkTaskSeenRequest {
    pub id: Uuid,
}

pub struct MarkTaskSeenUseCase {
    lookups: Lookups,
}

impl MarkTaskSeenUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: MarkTaskSeenRequest,
    ) -> Result<(), UseCaseError> {
        actor.caller().require_user()?;
        if !actor.scope_allows("task:update") {
            return Err(UseCaseError::Forbidden("task:update"));
        }
        let task = visible_task(&self.lookups, actor, request.id).await?;
        let me = responsibles::me(&self.lookups, actor, today())
            .await?
            .ok_or(UseCaseError::Forbidden("user"))?;
        if !task.is_responsible(&me) {
            return Ok(());
        }

        let action = ActionPerformed::new(actor, "tasks.task.seen", "task", task.id());
        self.lookups
            .tasks
            .mark_seen(actor.company_id(), task.id(), &me, action)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, integration};
    use crate::application::usecases::task::get::{GetTaskRequest, GetTaskUseCase};
    use crate::application::usecases::task::register::{RegisterTaskRequest, RegisterTaskUseCase};
    use crate::enterprise::entities::area::Area;
    use crate::enterprise::entities::task::Task;

    async fn registered(world: &World, area: &Area, by: &Actor, responsibles: Vec<Uuid>) -> Task {
        RegisterTaskUseCase::new(world.lookups(), world.store.clone())
            .handle(
                by,
                RegisterTaskRequest {
                    title: "Varrer".to_string(),
                    description: None,
                    notes: None,
                    area_id: area.id(),
                    sector_id: None,
                    requester_id: Some(world.ana),
                    responsibles: None,
                    responsible_ids: Some(responsibles),
                    priority: None,
                    deadline: None,
                    retry: None,
                },
            )
            .await
            .unwrap()
            .data
    }

    async fn is_new(world: &World, user_id: Uuid, id: Uuid) -> bool {
        let response = GetTaskUseCase::new(world.lookups())
            .handle(
                &world.member(user_id, &["task:read"]),
                GetTaskRequest { id },
            )
            .await
            .unwrap();
        response.labels.is_new(&response.data)
    }

    async fn seen(world: &World, actor: &Actor, id: Uuid) -> Result<(), UseCaseError> {
        MarkTaskSeenUseCase::new(world.lookups())
            .handle(actor, MarkTaskSeenRequest { id })
            .await
    }

    #[tokio::test]
    async fn a_task_is_new_only_to_who_got_it_from_someone_else_until_he_opens_it() {
        let world = World::new();
        let area = world.area("Geral");
        let task = registered(
            &world,
            &area,
            &world.owner(),
            vec![world.ana, world.joao, world.pedro],
        )
        .await;
        let id = task.id();
        let before = [
            is_new(&world, world.ana, id).await,
            is_new(&world, world.joao, id).await,
            is_new(&world, world.pedro, id).await,
        ];

        let joao = world.member(world.joao, &[]);
        seen(&world, &joao, id).await.unwrap();
        seen(&world, &joao, id).await.unwrap();

        assert_eq!(before, [false, true, true]);
        assert!(!is_new(&world, world.joao, id).await);
        assert!(is_new(&world, world.pedro, id).await);
        assert_eq!(world.store.task(id), Some(task));
        let seen: Vec<_> = world
            .store
            .actions()
            .into_iter()
            .filter(|action| action.action == "tasks.task.seen")
            .collect();
        assert_eq!(seen.len(), 1);
    }

    #[tokio::test]
    async fn a_task_given_by_an_integration_key_is_new() {
        let world = World::new();
        let area = world.area("Geral");
        let key = integration(world.company_id, &["task:create"]);

        let task = registered(&world, &area, &key, vec![world.joao]).await;

        assert!(is_new(&world, world.joao, task.id()).await);
    }

    #[tokio::test]
    async fn only_who_can_open_the_task_marks_it_and_a_reader_changes_nothing() {
        let world = World::new();
        let area = world.area("Geral");
        let task = registered(&world, &area, &world.owner(), vec![world.joao]).await;
        let actions = world.store.actions().len();

        let reader = world.member(world.pedro, &["task:read"]);
        seen(&world, &reader, task.id()).await.unwrap();
        let blind = seen(&world, &world.member(world.pedro, &[]), task.id()).await;
        let elsewhere = seen(&world, &world.stranger(), task.id()).await;
        let key = integration(world.company_id, &["task:read"]);
        let key = seen(&world, &key, task.id()).await;

        assert!(matches!(blind, Err(UseCaseError::Forbidden("task:read"))));
        assert!(matches!(elsewhere, Err(UseCaseError::NotFound("task"))));
        assert!(matches!(key, Err(UseCaseError::Forbidden(_))));
        assert!(is_new(&world, world.joao, task.id()).await);
        assert_eq!(world.store.actions().len(), actions);
    }
}
