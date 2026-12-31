use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, key_reused, once, record_removed};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, labels_of, require_sector_of_area, task_state, visible_task};
use crate::application::repositories::traits::unit_of_work::{Changes, TaskToNumber, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::require_active_area;
use crate::application::usecases::responsibles;
use crate::enterprise::entities::task::{NewTask, Task, UnnumberedTask};
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::people::{RESPONSIBLE_IDS, RESPONSIBLES, not_a_member};
use crate::enterprise::value_objects::person_ref::PersonRef;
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
    pub responsibles: Option<Vec<PersonRef>>,
    pub responsible_ids: Option<Vec<Uuid>>,
    pub priority: Option<Priority>,
    pub deadline: Option<NaiveDate>,
    pub retry: Option<RequestKey>,
}

pub struct RegisterTaskResponse {
    pub data: Task,
    pub labels: Labels,
    /// The task an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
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
        mut request: RegisterTaskRequest,
    ) -> Result<RegisterTaskResponse, UseCaseError> {
        actor.require("task:create")?;
        let attempt = request
            .retry
            .take()
            .map(|retry| Attempt::new(actor, retry))
            .transpose()?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.unit_of_work.saved_by(attempt),
            self.save(actor, request, attempt.as_ref()),
        )
        .await?;
        let (id, replayed) = match outcome {
            Outcome::Saved(id) => (id, false),
            Outcome::Replayed(id) => (id, true),
        };

        let task = self
            .lookups
            .tasks
            .find(actor.company_id(), id)
            .await?
            .ok_or_else(record_removed)?;
        if replayed && task.version() > 0 {
            visible_task(&self.lookups, actor, id)
                .await
                .map_err(|error| match error {
                    UseCaseError::Forbidden(_) => key_reused(),
                    other => other,
                })?;
        }
        let labels = labels_of(&self.lookups, actor, std::slice::from_ref(&task)).await?;
        Ok(RegisterTaskResponse {
            data: task,
            labels,
            replayed,
        })
    }

    async fn save(
        &self,
        actor: &Actor,
        request: RegisterTaskRequest,
        attempt: Option<&Attempt>,
    ) -> Result<Uuid, UseCaseError> {
        let company_id = actor.company_id();
        let requester_id =
            request
                .requester_id
                .or(actor.user_id())
                .ok_or_else(|| DomainError::Invalid {
                    field: "requester_id",
                    message: "Informe quem pediu a tarefa.".to_string(),
                })?;
        let today = today();
        let rules = if request.responsibles.is_some() {
            &RESPONSIBLES
        } else {
            &RESPONSIBLE_IDS
        };
        let people = match responsibles::choice(
            request.responsibles,
            request.responsible_ids,
            &RESPONSIBLES,
            &RESPONSIBLE_IDS,
        )? {
            Some(choice) => responsibles::chosen(&self.lookups, company_id, &choice, today).await?,
            None => Vec::new(),
        };
        let task = UnnumberedTask::new(NewTask {
            company_id,
            title: &TASK_TITLE,
            title_text: &request.title,
            description: request.description.as_deref(),
            notes: request.notes.as_deref(),
            area_id: Some(request.area_id),
            sector_id: request.sector_id,
            requester_id,
            rules,
            responsibles: &people,
            priority: request.priority.unwrap_or(Priority::Medium),
            deadline: request.deadline,
            origin: TaskOrigin::Manual,
        })?;
        require_active_area(&*self.lookups.areas, company_id, request.area_id).await?;
        require_sector_of_area(
            &*self.lookups.sectors,
            company_id,
            Some(request.area_id),
            request.sector_id,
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
        responsibles::require_current(
            &self.lookups,
            company_id,
            task.responsibles(),
            rules.field,
            today,
        )
        .await?;

        let without_login =
            responsibles::without_login(&self.lookups, company_id, task.responsibles(), today)
                .await?;
        let id = task.id();
        let action = ActionPerformed::new(actor, "tasks.task.register", "task", id)
            .personal_fields(PERSONAL_FIELDS);
        self.unit_of_work
            .commit(Changes {
                new_tasks: vec![TaskToNumber {
                    task,
                    action,
                    state: task_state,
                }],
                without_login,
                attempt: attempt.map(|attempt| (attempt.clone(), id)),
                ..Changes::default()
            })
            .await?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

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
            responsibles: None,
            responsible_ids: Some(responsibles),
            priority: Some(Priority::High),
            deadline: Some(days_from_today(3)),
            retry: None,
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
                "Escolha um membro ou um funcionário atual da companhia.".to_string()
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
    async fn more_than_ten_responsibles_and_a_long_description_are_refused_on_their_fields() {
        let world = World::new();
        let area = world.area("Geral");
        let eleven: Vec<Uuid> = (0..11).map(|_| Uuid::now_v7()).collect();

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(&world.owner(), request(area.id(), eleven))
                    .await
            ),
            (
                "responsible_ids",
                "Escolha no máximo 10 responsáveis.".to_string()
            )
        );
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        RegisterTaskRequest {
                            description: Some("a".repeat(10_001)),
                            ..request(area.id(), vec![world.joao])
                        }
                    )
                    .await
            ),
            (
                "description",
                "A descrição deve ter no máximo 10.000 caracteres.".to_string()
            )
        );
        assert!(world.store.tasks().is_empty());
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn repeated_responsibles_are_kept_once_in_the_order_sent() {
        let world = World::new();
        let area = world.area("Geral");

        let response = usecase(&world)
            .handle(
                &world.owner(),
                request(area.id(), vec![world.pedro, world.joao, world.pedro]),
            )
            .await
            .unwrap();

        assert_eq!(response.data.responsible_ids(), [world.pedro, world.joao]);
    }

    #[tokio::test]
    async fn a_requester_other_than_the_caller_must_be_a_member() {
        let world = World::new();
        let area = world.area("Geral");
        world.members.leave(world.company_id, world.pedro);
        let ana = world.member(world.ana, &["task:create"]);
        let by = |requester: Uuid| RegisterTaskRequest {
            requester_id: Some(requester),
            ..request(area.id(), vec![world.joao])
        };

        let stranger = usecase(&world).handle(&ana, by(Uuid::now_v7())).await;
        let left = usecase(&world).handle(&ana, by(world.pedro)).await;
        let member = usecase(&world).handle(&ana, by(world.joao)).await.unwrap();

        assert_eq!(
            invalid_field(stranger),
            (
                "requester_id",
                "Escolha um membro da companhia.".to_string()
            )
        );
        assert_eq!(invalid_field(left).0, "requester_id");
        assert_eq!(member.data.requester_id(), world.joao);
        assert_eq!(world.store.tasks().len(), 1);
    }

    #[tokio::test]
    async fn an_area_or_sector_of_another_company_is_not_a_valid_choice() {
        let world = World::new();
        let area = world.area("Geral");
        let elsewhere = World::new();
        let other_area = elsewhere.area("Geral");
        let other_sector = elsewhere.sector(&other_area, "Oficina", 7, &[]);

        let foreign_area = usecase(&world)
            .handle(&world.owner(), request(other_area.id(), vec![world.joao]))
            .await;
        let foreign_sector = usecase(&world)
            .handle(
                &world.owner(),
                RegisterTaskRequest {
                    sector_id: Some(other_sector.id()),
                    ..request(area.id(), vec![world.joao])
                },
            )
            .await;

        assert_eq!(
            invalid_field(foreign_area),
            ("area_id", "Escolha uma área ativa.".to_string())
        );
        assert_eq!(
            invalid_field(foreign_sector),
            (
                "sector_id",
                "Escolha um setor ativo desta área.".to_string()
            )
        );
    }

    #[tokio::test]
    async fn the_audit_record_holds_the_task_as_registered_and_names_no_subject() {
        let world = World::new();
        let area = world.area("Geral");

        let response = usecase(&world)
            .handle(
                &world.member(world.ana, &["task:create"]),
                RegisterTaskRequest {
                    description: Some("Moega 2".to_string()),
                    ..request(area.id(), vec![world.joao])
                },
            )
            .await
            .unwrap();

        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        assert_eq!(
            (action.action.as_str(), action.entity.as_str()),
            ("tasks.task.register", "task")
        );
        assert_eq!(action.entity_id, response.data.id());
        assert_eq!(action.company_id, Some(world.company_id));
        assert!(action.before.is_none());
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["number"], 1);
        assert_eq!(after["title"], "Trocar lâmpada da moega");
        assert_eq!(after["description"], "Moega 2");
        assert_eq!(after["status"], "to_do");
        assert_eq!(after["priority"], "high");
        assert_eq!(after["requester_id"], world.ana.to_string());
        assert_eq!(
            after["responsibles"],
            json!([{ "kind": "member", "id": world.joao }])
        );
        assert_eq!(
            after["origin"],
            json!({ "kind": "manual", "observation_id": null })
        );
        assert!(action.subject_ids.is_empty());
        assert!(action.read_permission.is_none());
    }

    #[tokio::test]
    async fn a_task_registered_by_a_key_is_audited_as_the_key() {
        let world = World::new();
        let area = world.area("Geral");
        let key = integration(world.company_id, &["task:create"]);

        usecase(&world)
            .handle(
                &key,
                RegisterTaskRequest {
                    requester_id: Some(world.ana),
                    ..request(area.id(), vec![world.joao])
                },
            )
            .await
            .unwrap();

        assert!(matches!(
            world.store.actions()[0].actor,
            shared_kernel::CallerKind::Integration(_)
        ));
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
