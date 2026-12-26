use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{ResponsibleData, TasksState};
use crate::application::usecases::labels::Labels;
use crate::application::usecases::task_step::TaskStepsResponse;
use crate::application::usecases::task_step::list::ListTaskStepsRequest;
use crate::application::usecases::task_step::register::RegisterTaskStepRequest;
use crate::application::usecases::task_step::remove::RemoveTaskStepRequest;
use crate::application::usecases::task_step::update::UpdateTaskStepRequest;
use crate::enterprise::entities::task_step::TaskStep;
use crate::enterprise::value_objects::person_ref::PersonRef;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterTaskStepBody {
    #[serde(default)]
    #[schema(example = "Pedir cotação em três lojas")]
    text: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateTaskStepBody {
    #[schema(example = "Pedir cotação em três lojas")]
    text: Option<String>,
    /// The place in the list, from 1; past the end is the last one.
    #[schema(example = 1)]
    position: Option<i32>,
    done: Option<bool>,
    /// With `text`: the text the screen showed; another one now answers `conflict`.
    seen_text: Option<String>,
    /// With `position`: the step's own place the screen showed; another one now answers `conflict`.
    seen_position: Option<i32>,
    /// With `position`: the step the screen showed in that place; another one there now answers
    /// `conflict`.
    seen_neighbour_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskStepData {
    id: Uuid,
    #[schema(example = "Pedir cotação em três lojas")]
    text: String,
    /// The place in the list, from 1.
    #[schema(example = 1)]
    position: usize,
    done: bool,
    #[schema(required = true)]
    done_by: Option<ResponsibleData>,
    #[schema(required = true)]
    done_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl TaskStepData {
    fn new(step: &TaskStep, position: usize, labels: &Labels) -> Self {
        Self {
            id: step.id(),
            text: step.text().to_string(),
            position,
            done: step.done().is_some(),
            done_by: step.done().map(|done| {
                let person = labels.normalized(PersonRef::Member(done.by));
                ResponsibleData::new(&labels.responsible(person))
            }),
            done_at: step.done().map(|done| done.at),
            created_at: step.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskStepListBody {
    data: Vec<TaskStepData>,
}

impl TaskStepListBody {
    fn new(response: &TaskStepsResponse) -> Self {
        Self {
            data: response
                .data
                .iter()
                .zip(1..)
                .map(|(step, position)| TaskStepData::new(step, position, &response.labels))
                .collect(),
        }
    }
}

#[utoipa::path(
    get,
    path = "/tasks/{id}/steps",
    operation_id = "tasks_task_step_list",
    tag = "tasks",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The task's id")),
    responses(
        (status = 200, description = "Every step of the task, in order", body = TaskStepListBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:read` or `task:update`: a task he isn't responsible for or one that doesn't exist (`forbidden`); an integration key", body = ErrorBody),
        (status = 404, description = "With `task:read` or `task:update`, no such task in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TaskStepListBody>, UseCaseError> {
    let response = usecases
        .list_task_steps
        .handle(&actor, ListTaskStepsRequest { task_id: id })
        .await?;
    Ok(Json(TaskStepListBody::new(&response)))
}

#[utoipa::path(
    post,
    path = "/tasks/{id}/steps",
    operation_id = "tasks_task_step_register",
    tag = "tasks",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The task's id"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per step, sent again with every retry of the same request. For 7 days, the same key and body answer the task's steps as they are now, and save nothing"),
    ),
    request_body(content = RegisterTaskStepBody, description = "The new step, which goes last"),
    responses(
        (status = 200, description = "The same `Idempotency-Key`, task and body again: every step of the task as it is now, with the one the first request saved; nothing is saved", body = TaskStepListBody),
        (status = 201, description = "Every step of the task, in order, with the new one", body = TaskStepListBody),
        (status = 400, description = "Malformed request or `Idempotency-Key`, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:update`: a task he isn't responsible for (`forbidden`); an integration key", body = ErrorBody),
        (status = 404, description = "With `task:read` or `task:update`, no such task in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid text (`invalid`, with `field`), the task already has 50 steps (`task_step_limit`), the `Idempotency-Key` already saved a step with another body (`idempotency_key_reused`), or that step was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<RegisterTaskStepBody>,
) -> Result<Response, UseCaseError> {
    let response = usecases
        .register_task_step
        .handle(
            &actor,
            RegisterTaskStepRequest {
                task_id: id,
                text: body.text,
                retry,
            },
        )
        .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((status, Json(TaskStepListBody::new(&response.steps))).into_response())
}

#[utoipa::path(
    patch,
    path = "/tasks/{id}/steps/{step_id}",
    operation_id = "tasks_task_step_update",
    tag = "tasks",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The task's id"),
        ("step_id" = Uuid, Path, description = "The step's id"),
    ),
    request_body(
        content = UpdateTaskStepBody,
        description = "Only the fields that change: a responsible sends `done`; `text` and `position` need `task:update` or being the requester"
    ),
    responses(
        (status = 200, description = "Every step of the task, in order, with the changes", body = TaskStepListBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:update`: `done` on a task he isn't responsible for, or `text` or `position` on one he didn't request (`forbidden`); an integration key", body = ErrorBody),
        (status = 404, description = "No such step in the task, or, with `task:read` or `task:update`, no such task in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The step was changed at the same time, or isn't what the `seen_` fields say (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid text or position (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath((id, step_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<UpdateTaskStepBody>,
) -> Result<Json<TaskStepListBody>, UseCaseError> {
    let response = usecases
        .update_task_step
        .handle(
            &actor,
            UpdateTaskStepRequest {
                task_id: id,
                step_id,
                text: body.text,
                position: body.position,
                done: body.done,
                seen_text: body.seen_text,
                seen_position: body.seen_position,
                seen_neighbour_id: body.seen_neighbour_id,
            },
        )
        .await?;
    Ok(Json(TaskStepListBody::new(&response)))
}

#[utoipa::path(
    delete,
    path = "/tasks/{id}/steps/{step_id}",
    operation_id = "tasks_task_step_remove",
    tag = "tasks",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The task's id"),
        ("step_id" = Uuid, Path, description = "The step's id"),
    ),
    responses(
        (status = 200, description = "The steps that stay, in order", body = TaskStepListBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:update`: a task he didn't request (`forbidden`); an integration key", body = ErrorBody),
        (status = 404, description = "No such step in the task, or, with `task:read` or `task:update`, no such task in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The step was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath((id, step_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<TaskStepListBody>, UseCaseError> {
    let response = usecases
        .remove_task_step
        .handle(
            &actor,
            RemoveTaskStepRequest {
                task_id: id,
                step_id,
            },
        )
        .await?;
    Ok(Json(TaskStepListBody::new(&response)))
}
