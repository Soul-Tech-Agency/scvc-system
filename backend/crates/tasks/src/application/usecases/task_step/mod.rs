pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::application::usecases::responsibles;
use crate::application::usecases::task::visible_task;
use crate::enterprise::entities::task::Task;
use crate::enterprise::entities::task_step::TaskStep;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::person_ref::PersonRef;

const PERSONAL_FIELDS: [&str; 1] = ["/text"];
const PERMISSION: &str = "task:update";

pub struct TaskStepsResponse {
    pub data: Vec<TaskStep>,
    pub labels: Labels,
}

fn step_state(step: &TaskStep, place: usize) -> Value {
    json!({
        "task_id": step.task_id(),
        "text": step.text(),
        "position": place,
        "done_by": step.done().map(|done| done.by),
        "done_at": step.done().map(|done| done.at),
    })
}

/// What the caller may do with the steps of a task: with `task:update` it only has to exist in
/// the company, as in the change of status; without it, he must be able to open it (ADR 0054 D6).
pub(in crate::application::usecases) struct Access {
    pub user_id: Uuid,
    /// A responsible, or `task:update`: adds and ticks the steps, and comments.
    pub works: bool,
    manages: bool,
}

pub(in crate::application::usecases) fn require(allowed: bool) -> Result<(), UseCaseError> {
    if allowed {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden(PERMISSION))
    }
}

/// The task whose steps and comments a person reaches: with `task:update` it only has to exist.
pub(in crate::application::usecases) async fn reachable_task(
    lookups: &Lookups,
    actor: &Actor,
    task_id: Uuid,
) -> Result<Task, UseCaseError> {
    if actor.has(PERMISSION) {
        return lookups
            .tasks
            .find(actor.company_id(), task_id)
            .await?
            .ok_or(UseCaseError::NotFound("task"));
    }
    visible_task(lookups, actor, task_id).await
}

pub(in crate::application::usecases) async fn access(
    lookups: &Lookups,
    actor: &Actor,
    task_id: Uuid,
) -> Result<Access, UseCaseError> {
    let user_id = actor.caller().require_user()?;
    let updates = actor.has(PERMISSION);
    let task = reachable_task(lookups, actor, task_id).await?;
    let in_scope = actor.scope_allows(PERMISSION);
    let responsible = !updates
        && in_scope
        && responsibles::me(lookups, actor, today())
            .await?
            .is_some_and(|me| task.is_responsible(&me));
    Ok(Access {
        user_id,
        works: updates || responsible,
        manages: updates || (in_scope && task.requester_id() == user_id),
    })
}

async fn steps_of(
    lookups: &Lookups,
    actor: &Actor,
    task_id: Uuid,
) -> Result<TaskStepsResponse, UseCaseError> {
    let data = lookups.steps.of_task(actor.company_id(), task_id).await?;
    let mut needs = Needs::default();
    for done in data.iter().filter_map(TaskStep::done) {
        needs.responsible(PersonRef::Member(done.by));
    }
    let labels = lookups.labels(actor.company_id(), &needs, today()).await?;
    Ok(TaskStepsResponse { data, labels })
}

fn found(steps: Vec<TaskStep>, id: Uuid) -> Result<(TaskStep, usize), UseCaseError> {
    steps
        .into_iter()
        .zip(1..)
        .find(|(step, _)| step.id() == id)
        .ok_or(UseCaseError::NotFound("step"))
}
