pub mod change_status;
pub mod get;
pub mod list;
pub mod list_mine;
pub mod register;
pub mod summary;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::sector_repository::SectorRepository;
use crate::application::repositories::traits::task_repository::TaskRepository;
use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::brasilia::today;

pub const PERSONAL_FIELDS: [&str; 4] = ["/title", "/description", "/notes", "/cancel_reason"];

pub fn task_state(task: &Task) -> Value {
    json!({
        "number": task.number(),
        "title": task.title(),
        "description": task.description(),
        "notes": task.notes(),
        "area_id": task.area_id(),
        "sector_id": task.sector_id(),
        "requester_id": task.requester_id(),
        "responsible_ids": task.responsible_ids(),
        "priority": task.priority().as_str(),
        "deadline": task.deadline(),
        "status": task.status().as_str(),
        "concluded_on": task.concluded_on(),
        "cancel_reason": task.cancel_reason(),
        "origin": {
            "kind": task.origin().kind(),
            "observation_id": task.origin().id(),
        },
    })
}

async fn require_sector_of_area(
    sectors: &dyn SectorRepository,
    company_id: Uuid,
    area_id: Uuid,
    sector_id: Option<Uuid>,
) -> Result<(), UseCaseError> {
    let Some(sector_id) = sector_id else {
        return Ok(());
    };
    let fits = sectors
        .find(company_id, sector_id)
        .await?
        .is_some_and(|sector| !sector.is_removed() && sector.area_id() == area_id);
    if fits {
        Ok(())
    } else {
        Err(DomainError::Invalid {
            field: "sector_id",
            message: "Escolha um setor ativo desta área.".to_string(),
        }
        .into())
    }
}

pub async fn visible_task(
    tasks: &dyn TaskRepository,
    actor: &Actor,
    id: Uuid,
) -> Result<Task, UseCaseError> {
    let task = tasks.find(actor.company_id(), id).await?;
    if actor.has("task:read") {
        return task.ok_or(UseCaseError::NotFound("task"));
    }
    match (task, actor.user_id()) {
        (Some(task), Some(user_id)) if task.is_responsible(user_id) => Ok(task),
        _ => Err(UseCaseError::Forbidden("task:read")),
    }
}

async fn labels_of(
    lookups: &Lookups,
    company_id: Uuid,
    tasks: &[Task],
) -> Result<Labels, UseCaseError> {
    let mut needs = Needs::default();
    for task in tasks {
        needs.task(task);
    }
    lookups.labels(company_id, &needs, today()).await
}
