pub mod change_status;
pub mod get;
pub mod list;
pub mod list_mine;
pub mod notice;
pub mod register;
pub mod seen;
pub mod summary;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::sector_repository::SectorRepository;
use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::application::usecases::responsibles;
use crate::enterprise::entities::task::{SECTOR_OUTSIDE_AREA, Task};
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
        "responsibles": task.responsibles().iter().map(|person| json!({"kind": person.kind(), "id": person.id()})).collect::<Vec<_>>(),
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

pub async fn require_sector_of_area(
    sectors: &dyn SectorRepository,
    company_id: Uuid,
    area_id: Option<Uuid>,
    sector_id: Option<Uuid>,
) -> Result<(), UseCaseError> {
    let Some(sector_id) = sector_id else {
        return Ok(());
    };
    let fits = sectors
        .find(company_id, sector_id)
        .await?
        .is_some_and(|sector| !sector.is_removed() && Some(sector.area_id()) == area_id);
    if fits {
        Ok(())
    } else {
        Err(DomainError::Invalid {
            field: "sector_id",
            message: SECTOR_OUTSIDE_AREA.to_string(),
        }
        .into())
    }
}

pub async fn visible_task(
    lookups: &Lookups,
    actor: &Actor,
    id: Uuid,
) -> Result<Task, UseCaseError> {
    let task = lookups.tasks.find(actor.company_id(), id).await?;
    if actor.has("task:read") {
        return task.ok_or(UseCaseError::NotFound("task"));
    }
    let Some(task) = task else {
        return Err(UseCaseError::Forbidden("task:read"));
    };
    match responsibles::me(lookups, actor, today()).await? {
        Some(me) if task.is_responsible(&me) => Ok(task),
        _ => Err(UseCaseError::Forbidden("task:read")),
    }
}

async fn labels_of(
    lookups: &Lookups,
    actor: &Actor,
    tasks: &[Task],
) -> Result<Labels, UseCaseError> {
    let company_id = actor.company_id();
    let mut needs = Needs::default();
    needs.caller(actor.user_id());
    for task in tasks {
        needs.task(task);
    }
    let mut labels = lookups.labels(company_id, &needs, today()).await?;
    let his: Vec<Uuid> = tasks
        .iter()
        .filter(|task| labels.caller_is_responsible(task))
        .map(Task::id)
        .collect();
    if let Some(me) = labels.me().filter(|_| !his.is_empty()) {
        labels.mark_new(lookups.tasks.new_among(company_id, &me, &his).await?);
    }
    Ok(labels)
}
