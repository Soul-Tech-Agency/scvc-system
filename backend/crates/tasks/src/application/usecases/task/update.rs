use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, labels_of, require_sector_of_area, task_state};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::{added, require_active_area, require_members};
use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::people::RESPONSIBLES;
use crate::enterprise::value_objects::priority::Priority;

pub struct UpdateTaskRequest {
    pub id: Uuid,
    pub title: Option<String>,
    pub description: Option<Option<String>>,
    pub notes: Option<Option<String>>,
    pub area_id: Option<Uuid>,
    pub sector_id: Option<Option<Uuid>>,
    pub requester_id: Option<Uuid>,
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
        if let Some(responsible_ids) = request.responsible_ids.as_deref() {
            task.set_responsibles(&RESPONSIBLES, responsible_ids)?;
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
        task.place(
            request.area_id.unwrap_or(task.area_id()),
            request.sector_id.unwrap_or(task.sector_id()),
        );

        if task != before {
            if task.area_id() != before.area_id() {
                require_active_area(&*self.lookups.areas, company_id, task.area_id()).await?;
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
            require_members(
                &*self.lookups.members,
                company_id,
                &added(before.responsible_ids(), task.responsible_ids()),
                RESPONSIBLES.field,
            )
            .await?;

            let action = ActionPerformed::new(actor, "tasks.task.update", "task", task.id())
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
        Ok(UpdateTaskResponse { data: task, labels })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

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
                    area_id: Some(barracao.id()),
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
            (barracao.id(), Some(oficina.id()))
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
                if message == "Escolha um membro da companhia."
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
