use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, labels_of, require_sector_of_area, task_state};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::{require_active_area, require_members};
use crate::enterprise::entities::task::{NewTask, Task};
use crate::enterprise::value_objects::people::{RESPONSIBLES, not_a_member};
use crate::enterprise::value_objects::priority::Priority;
use crate::enterprise::value_objects::task_origin::TaskOrigin;
use crate::enterprise::value_objects::text::TASK_TITLE;

pub struct RegisterTaskRequest {
    pub title: String,
    pub description: Option<String>,
    pub notes: Option<String>,
    pub area_id: Uuid,
    pub sector_id: Option<Uuid>,
    pub requester_id: Option<Uuid>,
    pub responsible_ids: Vec<Uuid>,
    pub priority: Option<Priority>,
    pub deadline: Option<NaiveDate>,
}

pub struct RegisterTaskResponse {
    pub data: Task,
    pub labels: Labels,
}

pub struct RegisterTaskUseCase {
    lookups: Lookups,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl RegisterTaskUseCase {
    pub fn new(lookups: Lookups, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
        Self {
            lookups,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterTaskRequest,
    ) -> Result<RegisterTaskResponse, UseCaseError> {
        actor.require("task:create")?;

        let company_id = actor.company_id();
        let requester_id =
            request
                .requester_id
                .or(actor.user_id())
                .ok_or_else(|| DomainError::Invalid {
                    field: "requester_id",
                    message: "Informe quem pediu a tarefa.".to_string(),
                })?;
        let number = self.lookups.tasks.next_number(company_id).await?;
        let task = Task::new(NewTask {
            company_id,
            number,
            title: &TASK_TITLE,
            title_text: &request.title,
            description: request.description.as_deref(),
            notes: request.notes.as_deref(),
            area_id: request.area_id,
            sector_id: request.sector_id,
            requester_id,
            responsibles: &RESPONSIBLES,
            responsible_ids: &request.responsible_ids,
            priority: request.priority.unwrap_or(Priority::Medium),
            deadline: request.deadline,
            origin: TaskOrigin::Manual,
        })?;
        require_active_area(&*self.lookups.areas, company_id, task.area_id()).await?;
        require_sector_of_area(
            &*self.lookups.sectors,
            company_id,
            task.area_id(),
            task.sector_id(),
        )
        .await?;
        if actor.user_id() != Some(requester_id)
            && !self
                .lookups
                .members
                .members(company_id, &[requester_id])
                .await?
                .contains(&requester_id)
        {
            return Err(not_a_member("requester_id").into());
        }
        require_members(
            &*self.lookups.members,
            company_id,
            task.responsible_ids(),
            RESPONSIBLES.field,
        )
        .await?;

        let action = ActionPerformed::new(actor, "tasks.task.register", "task", task.id())
            .after(task_state(&task))
            .personal_fields(PERSONAL_FIELDS);
        self.unit_of_work
            .commit(Changes {
                tasks: vec![Stored::New(task.clone())],
                actions: vec![action],
                ..Changes::default()
            })
            .await?;

        let labels = labels_of(&self.lookups, company_id, std::slice::from_ref(&task)).await?;
        Ok(RegisterTaskResponse { data: task, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today, integration};
    use crate::enterprise::entities::area::Area;
    use crate::enterprise::value_objects::task_status::TaskStatus;

    fn usecase(world: &World) -> RegisterTaskUseCase {
        RegisterTaskUseCase::new(world.lookups(), world.store.clone())
    }

    fn request(area_id: Uuid, responsibles: Vec<Uuid>) -> RegisterTaskRequest {
        RegisterTaskRequest {
            title: "Trocar lâmpada da moega".to_string(),
            description: None,
            notes: None,
            area_id,
            sector_id: None,
            requester_id: None,
            responsible_ids: responsibles,
            priority: Some(Priority::High),
            deadline: Some(days_from_today(3)),
        }
    }

    fn invalid_field(result: Result<RegisterTaskResponse, UseCaseError>) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
            Err(other) => panic!("expected invalid, got {other:?}"),
            Ok(_) => panic!("expected invalid, got a task"),
        }
    }

    #[tokio::test]
    async fn the_first_task_is_number_1_to_do_requested_by_the_caller() {
        let world = World::new();
        let area = world.area("Silos e Armazenagem");
        let ana = world.member(world.ana, &["task:create"]);

        let response = usecase(&world)
            .handle(&ana, request(area.id(), vec![world.joao, world.pedro]))
            .await
            .unwrap();

        let task = response.data;
        assert_eq!(task.number(), 1);
        assert_eq!(task.status(), TaskStatus::ToDo);
        assert_eq!(task.requester_id(), world.ana);
        assert_eq!(task.responsible_ids(), [world.joao, world.pedro]);
        assert_eq!(task.priority(), Priority::High);
        assert_eq!(
            response.labels.person(world.joao).name.as_deref(),
            Some("João")
        );
        assert_eq!(world.store.task(task.id()), Some(task));
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "tasks.task.register");
        assert_eq!(
            action.personal_fields,
            ["/title", "/description", "/notes", "/cancel_reason"]
        );
    }

    #[tokio::test]
    async fn numbers_follow_per_company_and_the_priority_defaults_to_medium() {
        let world = World::new();
        let area = world.area("Geral");
        world.task(&area, &[world.joao]);
        let other = World::new();
        let other_area = other.area("Geral");

        let second = usecase(&world)
            .handle(
                &world.owner(),
                RegisterTaskRequest {
                    priority: None,
                    ..request(area.id(), vec![world.joao])
                },
            )
            .await
            .unwrap();
        let first_elsewhere = usecase(&other)
            .handle(&other.owner(), request(other_area.id(), vec![other.joao]))
            .await
            .unwrap();

        assert_eq!(second.data.number(), 2);
        assert_eq!(second.data.priority(), Priority::Medium);
        assert_eq!(first_elsewhere.data.number(), 1);
    }

    #[tokio::test]
    async fn a_title_and_a_responsible_are_required() {
        let world = World::new();
        let area = world.area("Geral");

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        RegisterTaskRequest {
                            title: " ".to_string(),
                            ..request(area.id(), vec![world.joao])
                        }
                    )
                    .await
            ),
            ("title", "Informe a tarefa.".to_string())
        );
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(&world.owner(), request(area.id(), vec![]))
                    .await
            ),
            (
                "responsible_ids",
                "Escolha pelo menos um responsável.".to_string()
            )
        );
    }

    #[tokio::test]
    async fn a_responsible_who_is_not_a_member_is_invalid() {
        let world = World::new();
        let area = world.area("Geral");
        world.members.leave(world.company_id, world.pedro);

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        request(area.id(), vec![world.joao, world.pedro])
                    )
                    .await
            ),
            (
                "responsible_ids",
                "Escolha um membro da companhia.".to_string()
            )
        );
    }

    #[tokio::test]
    async fn a_removed_area_or_a_sector_of_another_area_is_invalid() {
        let world = World::new();
        let area = world.area("Geral");
        let other = world.area("Barracão");
        let sector = world.sector(&other, "Oficina", 7, &[]);
        let mut removed = Area::new(world.company_id, "Antiga").unwrap();
        removed.remove(chrono::Utc::now());
        world.store.add_area(removed.clone());

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(&world.owner(), request(removed.id(), vec![world.joao]))
                    .await
            ),
            ("area_id", "Escolha uma área ativa.".to_string())
        );
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        RegisterTaskRequest {
                            sector_id: Some(sector.id()),
                            ..request(area.id(), vec![world.joao])
                        }
                    )
                    .await
            ),
            (
                "sector_id",
                "Escolha um setor ativo desta área.".to_string()
            )
        );
    }

    #[tokio::test]
    async fn an_integration_key_must_name_a_member_as_requester() {
        let world = World::new();
        let area = world.area("Geral");
        let key = integration(world.company_id, &["task:create"]);

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(&key, request(area.id(), vec![world.joao]))
                    .await
            )
            .0,
            "requester_id"
        );
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &key,
                        RegisterTaskRequest {
                            requester_id: Some(Uuid::now_v7()),
                            ..request(area.id(), vec![world.joao])
                        }
                    )
                    .await
            ),
            (
                "requester_id",
                "Escolha um membro da companhia.".to_string()
            )
        );
        let response = usecase(&world)
            .handle(
                &key,
                RegisterTaskRequest {
                    requester_id: Some(world.ana),
                    ..request(area.id(), vec![world.joao])
                },
            )
            .await
            .unwrap();
        assert_eq!(response.data.requester_id(), world.ana);
    }

    #[tokio::test]
    async fn needs_task_create() {
        let world = World::new();
        let area = world.area("Geral");

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(world.joao, &["task:update"]),
                    request(area.id(), vec![world.joao])
                )
                .await,
            Err(UseCaseError::Forbidden("task:create"))
        ));
    }
}
