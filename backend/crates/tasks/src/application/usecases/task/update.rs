use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, labels_of, require_sector_of_area, task_state};
use crate::application::repositories::traits::unit_of_work::{Changes, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::responsibles;
use crate::application::usecases::{not_an_active_area, require_active_area, require_members};
use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::people::{RESPONSIBLE_IDS, RESPONSIBLES};
use crate::enterprise::value_objects::person_ref::PersonRef;
use crate::enterprise::value_objects::priority::Priority;

pub struct UpdateTaskRequest {
    pub id: Uuid,
    pub title: Option<String>,
    pub description: Option<Option<String>>,
    pub notes: Option<Option<String>>,
    /// `Some(None)` is refused: a task never loses its area.
    pub area_id: Option<Option<Uuid>>,
    pub sector_id: Option<Option<Uuid>>,
    pub requester_id: Option<Uuid>,
    pub responsibles: Option<Vec<PersonRef>>,
    pub responsible_ids: Option<Vec<Uuid>>,
    pub priority: Option<Priority>,
    pub deadline: Option<Option<NaiveDate>>,
}

pub struct UpdateTaskResponse {
    pub data: Task,
    pub labels: Labels,
}

pub struct UpdateTaskUseCase {
    lookups: Lookups,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl UpdateTaskUseCase {
    pub fn new(lookups: Lookups, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
        Self {
            lookups,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateTaskRequest,
    ) -> Result<UpdateTaskResponse, UseCaseError> {
        actor.require("task:update")?;

        let company_id = actor.company_id();
        let before = self
            .lookups
            .tasks
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("task"))?;
        let mut task = before.clone();
        if let Some(title) = request.title.as_deref() {
            task.set_title(title)?;
        }
        if let Some(description) = request.description.as_ref() {
            task.set_description(description.as_deref())?;
        }
        if let Some(notes) = request.notes.as_ref() {
            task.set_notes(notes.as_deref())?;
        }
        let today = today();
        let mut field = RESPONSIBLES.field;
        if let Some(choice) = responsibles::choice(
            request.responsibles,
            request.responsible_ids,
            &RESPONSIBLES,
            &RESPONSIBLE_IDS,
        )? {
            field = choice.rules.field;
            let people = responsibles::chosen(&self.lookups, company_id, &choice, today).await?;
            task.set_responsibles(choice.rules, &people)?;
        }
        if let Some(requester_id) = request.requester_id {
            task.set_requester(requester_id);
        }
        if let Some(priority) = request.priority {
            task.set_priority(priority);
        }
        if let Some(deadline) = request.deadline {
            task.set_deadline(deadline);
        }
        let area_id = match request.area_id {
            Some(None) => return Err(not_an_active_area()),
            Some(area_id) => area_id,
            None => task.area_id(),
        };
        task.place(area_id, request.sector_id.unwrap_or(task.sector_id()))?;

        if task != before {
            let kept =
                responsibles::canonical(&self.lookups, company_id, before.responsibles(), today)
                    .await?;
            if let Some(area_id) = task.area_id()
                && task.area_id() != before.area_id()
            {
                require_active_area(&*self.lookups.areas, company_id, area_id).await?;
            }
            if task.area_id() != before.area_id() || task.sector_id() != before.sector_id() {
                require_sector_of_area(
                    &*self.lookups.sectors,
                    company_id,
                    task.area_id(),
                    task.sector_id(),
                )
                .await?;
            }
            if task.requester_id() != before.requester_id() {
                require_members(
                    &*self.lookups.members,
                    company_id,
                    &[task.requester_id()],
                    "requester_id",
                )
                .await?;
            }
            responsibles::require_current(
                &self.lookups,
                company_id,
                &responsibles::added(&kept, task.responsibles()),
                field,
                today,
            )
            .await?;

            let without_login =
                responsibles::without_login(&self.lookups, company_id, task.responsibles(), today)
                    .await?;
            let action = ActionPerformed::new(actor, "tasks.task.update", "task", task.id())
                .before(task_state(&before))
                .after(task_state(&task))
                .personal_fields(PERSONAL_FIELDS);
            self.unit_of_work
                .commit(Changes {
                    tasks: vec![task.clone()],
                    assigned_by: actor.user_id(),
                    linked: before
                        .responsibles()
                        .iter()
                        .zip(&kept)
                        .filter_map(|(stored, now)| Some((stored.user_id()?, now.partner_id()?)))
                        .collect(),
                    without_login,
                    actions: vec![action],
                    ..Changes::default()
                })
                .await?;
        }

        let labels = labels_of(&self.lookups, actor, std::slice::from_ref(&task)).await?;
        Ok(UpdateTaskResponse { data: task, labels })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::DomainError;

    use crate::application::repositories::traits::unit_of_work::Stored;

    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today};

    fn usecase(world: &World) -> UpdateTaskUseCase {
        UpdateTaskUseCase::new(world.lookups(), world.store.clone())
    }

    fn change(id: Uuid) -> UpdateTaskRequest {
        UpdateTaskRequest {
            id,
            title: None,
            description: None,
            notes: None,
            area_id: None,
            sector_id: None,
            requester_id: None,
            responsibles: None,
            responsible_ids: None,
            priority: None,
            deadline: None,
        }
    }

    #[tokio::test]
    async fn changes_the_fields_sent_and_records_before_and_after() {
        let world = World::new();
        let area = world.area("Geral");
        let barracao = world.area("Barracão");
        let oficina = world.sector(&barracao, "Oficina", 7, &[]);
        let task = world.task(&area, &[world.joao]);

        let response = usecase(&world)
            .handle(
                &world.member(world.ana, &["task:update"]),
                UpdateTaskRequest {
                    title: Some("Trocar as duas lâmpadas".to_string()),
                    description: Some(Some("Moega 2".to_string())),
                    area_id: Some(Some(barracao.id())),
                    sector_id: Some(Some(oficina.id())),
                    responsible_ids: Some(vec![world.pedro]),
                    priority: Some(Priority::Low),
                    deadline: Some(Some(days_from_today(2))),
                    ..change(task.id())
                },
            )
            .await
            .unwrap();

        let updated = response.data;
        assert_eq!(updated.title(), "Trocar as duas lâmpadas");
        assert_eq!(updated.description(), Some("Moega 2"));
        assert_eq!(
            (updated.area_id(), updated.sector_id()),
            (Some(barracao.id()), Some(oficina.id()))
        );
        assert_eq!(updated.responsible_ids(), [world.pedro]);
        assert_eq!(updated.deadline(), Some(days_from_today(2)));
        assert_eq!(updated.number(), task.number());
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "tasks.task.update");
        assert_eq!(
            action.before.as_ref().unwrap()["title"],
            "Trocar lâmpada da moega"
        );
        assert_eq!(
            world.store.task(task.id()).unwrap().version(),
            task.version() + 1
        );
    }

    #[tokio::test]
    async fn an_unchanged_task_writes_nothing_and_null_clears_the_deadline() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task_with(
            &area,
            &[world.joao],
            Some(days_from_today(1)),
            Priority::Medium,
        );

        usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    title: Some(task.title().to_string()),
                    ..change(task.id())
                },
            )
            .await
            .unwrap();
        assert!(world.store.actions().is_empty());

        let cleared = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    deadline: Some(None),
                    ..change(task.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(cleared.data.deadline(), None);
    }

    #[tokio::test]
    async fn keeps_a_responsible_who_left_but_never_adds_one() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.pedro]);
        world.members.leave(world.company_id, world.pedro);

        let kept = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    responsible_ids: Some(vec![world.pedro, world.joao]),
                    ..change(task.id())
                },
            )
            .await
            .unwrap();
        let other = world.task(&area, &[world.joao]);
        let refused = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    responsible_ids: Some(vec![world.pedro]),
                    ..change(other.id())
                },
            )
            .await;

        assert_eq!(kept.data.responsible_ids(), [world.pedro, world.joao]);
        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid { field: "responsible_ids", message }))
                if message == "Escolha um membro ou um funcionário atual da companhia."
        ));
    }

    #[tokio::test]
    async fn a_sector_must_belong_to_the_area() {
        let world = World::new();
        let area = world.area("Geral");
        let barracao = world.area("Barracão");
        let oficina = world.sector(&barracao, "Oficina", 7, &[]);
        let task = world.task(&area, &[world.joao]);

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.owner(),
                    UpdateTaskRequest {
                        sector_id: Some(Some(oficina.id())),
                        ..change(task.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "sector_id",
                ..
            }))
        ));
    }

    fn invalid_of(result: Result<UpdateTaskResponse, UseCaseError>) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
            Err(other) => panic!("expected invalid, got {other:?}"),
            Ok(_) => panic!("expected invalid, got a task"),
        }
    }

    #[tokio::test]
    async fn a_new_requester_must_be_a_member_and_a_new_area_must_be_active() {
        let world = World::new();
        let area = world.area("Geral");
        let mut gone =
            crate::enterprise::entities::area::Area::new(world.company_id, "Antiga").unwrap();
        gone.remove(chrono::Utc::now());
        world.store.add_area(gone.clone());
        let task = world.task(&area, &[world.joao]);
        world.members.leave(world.company_id, world.pedro);

        let stranger = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    requester_id: Some(Uuid::now_v7()),
                    ..change(task.id())
                },
            )
            .await;
        let left = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    requester_id: Some(world.pedro),
                    ..change(task.id())
                },
            )
            .await;
        let removed_area = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    area_id: Some(Some(gone.id())),
                    ..change(task.id())
                },
            )
            .await;
        let member = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    requester_id: Some(world.joao),
                    ..change(task.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(
            invalid_of(stranger),
            (
                "requester_id",
                "Escolha um membro da companhia.".to_string()
            )
        );
        assert_eq!(invalid_of(left).0, "requester_id");
        assert_eq!(
            invalid_of(removed_area),
            ("area_id", "Escolha uma área ativa.".to_string())
        );
        assert_eq!(member.data.requester_id(), world.joao);
        assert_eq!(world.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn changing_the_area_asks_to_clear_or_change_the_sector_of_the_old_one() {
        let world = World::new();
        let barracao = world.area("Barracão");
        let geral = world.area("Geral");
        let oficina = world.sector(&barracao, "Oficina", 7, &[]);
        let mut task = world.task(&barracao, &[world.joao]);
        task.place(Some(barracao.id()), Some(oficina.id())).unwrap();
        world
            .store
            .commit(Changes {
                tasks: vec![task.clone()],
                ..Changes::default()
            })
            .await
            .unwrap();

        let kept_sector = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    area_id: Some(Some(geral.id())),
                    ..change(task.id())
                },
            )
            .await;
        let cleared = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    area_id: Some(Some(geral.id())),
                    sector_id: Some(None),
                    ..change(task.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(invalid_of(kept_sector).0, "sector_id");
        assert_eq!(
            (cleared.data.area_id(), cleared.data.sector_id()),
            (Some(geral.id()), None)
        );
    }

    #[tokio::test]
    async fn a_task_keeps_its_removed_sector_while_something_else_changes() {
        let world = World::new();
        let area = world.area("Barracão");
        let oficina = world.sector(&area, "Oficina", 7, &[]);
        let mut task = world.task(&area, &[world.joao]);
        task.place(Some(area.id()), Some(oficina.id())).unwrap();
        let mut removed = oficina.clone();
        removed.remove(chrono::Utc::now());
        world
            .store
            .commit(Changes {
                tasks: vec![task.clone()],
                sectors: vec![Stored::Changed(removed)],
                ..Changes::default()
            })
            .await
            .unwrap();

        let response = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    title: Some("Consertar a bancada".to_string()),
                    ..change(task.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.sector_id(), Some(oficina.id()));
        assert_eq!(response.data.title(), "Consertar a bancada");
    }

    #[tokio::test]
    async fn the_texts_and_the_responsibles_keep_their_limits_on_update() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);
        let eleven: Vec<Uuid> = (0..11).map(|_| Uuid::now_v7()).collect();

        let blank_title = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    title: Some("  ".to_string()),
                    ..change(task.id())
                },
            )
            .await;
        let long_notes = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    notes: Some(Some("n".repeat(10_001))),
                    ..change(task.id())
                },
            )
            .await;
        let nobody = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    responsible_ids: Some(vec![]),
                    ..change(task.id())
                },
            )
            .await;
        let too_many = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    responsible_ids: Some(eleven),
                    ..change(task.id())
                },
            )
            .await;

        assert_eq!(
            invalid_of(blank_title),
            ("title", "Informe a tarefa.".to_string())
        );
        assert_eq!(invalid_of(long_notes).0, "notes");
        assert_eq!(
            invalid_of(nobody),
            (
                "responsible_ids",
                "Escolha pelo menos um responsável.".to_string()
            )
        );
        assert_eq!(
            invalid_of(too_many),
            (
                "responsible_ids",
                "Escolha no máximo 10 responsáveis.".to_string()
            )
        );
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn another_companys_task_is_not_found_and_changes_nothing() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);

        let result = usecase(&world)
            .handle(
                &world.stranger(),
                UpdateTaskRequest {
                    title: Some("Outra".to_string()),
                    ..change(task.id())
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("task"))));
        assert_eq!(
            world.store.task(task.id()).unwrap().title(),
            "Trocar lâmpada da moega"
        );
    }

    #[tokio::test]
    async fn the_audit_marks_the_free_texts_and_keeps_every_change_in_before_and_after() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);

        usecase(&world)
            .handle(
                &world.member(world.ana, &["task:update"]),
                UpdateTaskRequest {
                    notes: Some(Some("Ligar antes".to_string())),
                    deadline: Some(Some(days_from_today(4))),
                    priority: Some(Priority::High),
                    ..change(task.id())
                },
            )
            .await
            .unwrap();

        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        assert_eq!(action.action, "tasks.task.update");
        assert_eq!(action.entity_id, task.id());
        let (before, after) = (
            action.before.as_ref().unwrap(),
            action.after.as_ref().unwrap(),
        );
        assert_eq!(before["notes"], serde_json::Value::Null);
        assert_eq!(after["notes"], "Ligar antes");
        assert_eq!(before["priority"], "medium");
        assert_eq!(after["priority"], "high");
        assert_eq!(after["deadline"], json!(days_from_today(4)));
        assert_eq!(
            action.personal_fields,
            ["/title", "/description", "/notes", "/cancel_reason"]
        );
        assert!(action.subject_ids.is_empty());
    }

    #[tokio::test]
    async fn the_current_deadline_decides_the_situation_also_of_a_concluded_task() {
        let world = World::new();
        let area = world.area("Geral");
        let mut task = world.task_with(
            &area,
            &[world.joao],
            Some(days_from_today(-5)),
            Priority::Medium,
        );
        task.change_status(
            crate::enterprise::value_objects::task_status::TaskStatus::Done,
            None,
            None,
            crate::enterprise::value_objects::brasilia::today(),
        )
        .unwrap();
        world
            .store
            .commit(Changes {
                tasks: vec![task.clone()],
                ..Changes::default()
            })
            .await
            .unwrap();
        let today = crate::enterprise::value_objects::brasilia::today();
        let stored = world.store.task(task.id()).unwrap();
        assert_eq!(
            stored.reading(today).map(|reading| reading.days_late),
            Some(Some(5))
        );

        let moved = usecase(&world)
            .handle(
                &world.owner(),
                UpdateTaskRequest {
                    deadline: Some(Some(days_from_today(1))),
                    ..change(task.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(
            moved.data.reading(today).map(|reading| reading.days_late),
            Some(None)
        );
    }

    #[tokio::test]
    async fn a_responsible_without_task_update_changes_nothing() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(world.joao, &[]),
                    UpdateTaskRequest {
                        deadline: Some(Some(days_from_today(9))),
                        ..change(task.id())
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("task:update"))
        ));
    }
}
