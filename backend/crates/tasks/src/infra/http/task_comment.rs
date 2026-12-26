use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::storage::OriginalName;
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::observation::ObservationSectorData;
use super::{
    AttachmentKindData, ObservationSituationData, ResponsibleData, TaskFileKindData,
    TaskStatusData, TasksState, TimelineKindData, bad_query,
};
use crate::application::repositories::traits::task_timeline_repository::{
    TimelineCursor, TimelineItem,
};
use crate::application::usecases::labels::Labels;
use crate::application::usecases::task_comment::get::GetTaskCommentRequest;
use crate::application::usecases::task_comment::register::RegisterTaskCommentRequest;
use crate::application::usecases::task_comment::timeline::GetTaskTimelineRequest;
use crate::application::usecases::task_comment::update::UpdateTaskCommentRequest;
use crate::application::usecases::task_comment::{TimelineResponse, TimelineView};
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::value_objects::person_ref::PersonRef;

const PAGE: usize = 30;
const MAX_PAGE: usize = 100;
const LAST_INSTANT: i64 = 253_402_300_799_999_999;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterTaskCommentBody {
    #[serde(default)]
    #[schema(example = "A loja entrega na terça")]
    text: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateTaskCommentBody {
    #[serde(default)]
    #[schema(example = "A loja entrega na quarta")]
    text: String,
    /// The text the screen showed; another one now answers `conflict`.
    seen_text: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimelineCommentData {
    #[schema(example = "A loja entrega na terça")]
    text: String,
    #[schema(required = true)]
    edited_at: Option<DateTime<Utc>>,
    /// Whether the caller is its author and may correct it.
    editable: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimelineAttachmentData {
    id: Uuid,
    kind: AttachmentKindData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimelineOpenedTaskData {
    id: Uuid,
    number: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimelineObservationData {
    date: NaiveDate,
    #[schema(required = true)]
    sector: Option<ObservationSectorData>,
    #[schema(required = true)]
    point: Option<String>,
    text: String,
    situation: ObservationSituationData,
    /// The photos and videos not removed.
    attachments: Vec<TimelineAttachmentData>,
    #[schema(required = true)]
    opened_task: Option<TimelineOpenedTaskData>,
}

impl TimelineObservationData {
    fn new(observation: &Observation, labels: &Labels) -> Self {
        Self {
            date: observation.date(),
            sector: observation
                .sector_id()
                .map(|sector_id| ObservationSectorData::new(sector_id, labels)),
            point: observation.point().map(str::to_string),
            text: observation.text().to_string(),
            situation: observation.situation().into(),
            attachments: labels
                .attachments_of(observation.id())
                .iter()
                .filter(|attachment| attachment.removal().is_none())
                .map(|attachment| TimelineAttachmentData {
                    id: attachment.id(),
                    kind: attachment.kind().into(),
                })
                .collect(),
            opened_task: labels
                .opened_by(observation.id())
                .map(|task| TimelineOpenedTaskData {
                    id: task.id(),
                    number: task.number(),
                }),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimelineStatusData {
    from: TaskStatusData,
    to: TaskStatusData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimelineFileData {
    kind: TaskFileKindData,
    /// `null` once the file was removed, and always for the assistant.
    #[schema(required = true, example = "orcamento.pdf")]
    name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimelineEntryData {
    /// `comment`, `observation`, `status` and `concluded` come with the field of their name;
    /// `file_added` and `file_removed` with `file`; `created` with none.
    kind: TimelineKindData,
    /// The comment's, the observation's, the change's or the file's id; the task's on `created` and
    /// `concluded`.
    id: Uuid,
    /// When it entered; the end of the day on `concluded`.
    at: DateTime<Utc>,
    /// Who did it; `null` for an integration, and for what was made before the history existed.
    #[schema(required = true)]
    author: Option<ResponsibleData>,
    /// Whether an integration key did it.
    integration: bool,
    #[schema(required = true)]
    comment: Option<TimelineCommentData>,
    #[schema(required = true)]
    observation: Option<TimelineObservationData>,
    #[schema(required = true)]
    status: Option<TimelineStatusData>,
    #[schema(required = true)]
    file: Option<TimelineFileData>,
    /// The date of a conclusion made before the history existed.
    #[schema(required = true)]
    concluded_on: Option<NaiveDate>,
}

impl TimelineEntryData {
    fn new(view: &TimelineView, labels: &Labels) -> Self {
        let entry = &view.entry;
        let mut data = Self {
            kind: entry.kind().into(),
            id: entry.id,
            at: entry.at,
            author: None,
            integration: false,
            comment: None,
            observation: None,
            status: None,
            file: None,
            concluded_on: None,
        };
        let person = |user_id: Uuid| {
            let person = labels.normalized(PersonRef::Member(user_id));
            ResponsibleData::new(&labels.responsible(person))
        };
        match &entry.item {
            TimelineItem::Comment(comment) => {
                data.author = Some(person(comment.author_id()));
                data.comment = Some(TimelineCommentData {
                    text: comment.text().to_string(),
                    edited_at: comment.edited_at(),
                    editable: view.editable,
                });
            }
            TimelineItem::Observation(observation) => {
                data.author = Some(person(observation.author_id()));
                data.observation = Some(TimelineObservationData::new(observation, labels));
            }
            TimelineItem::Created { by, recorded } => {
                data.author = by.map(person);
                data.integration = *recorded && by.is_none();
            }
            TimelineItem::Status { from, to, by } => {
                data.author = by.map(person);
                data.integration = by.is_none();
                data.status = Some(TimelineStatusData {
                    from: (*from).into(),
                    to: (*to).into(),
                });
            }
            TimelineItem::Concluded(date) => data.concluded_on = Some(*date),
            TimelineItem::FileAdded { kind, name, by } => {
                data.author = Some(person(*by));
                data.file = Some(TimelineFileData {
                    kind: (*kind).into(),
                    name: name.as_ref().map(OriginalName::as_str).map(str::to_string),
                });
            }
            TimelineItem::FileRemoved { kind, by } => {
                data.author = Some(person(*by));
                data.file = Some(TimelineFileData {
                    kind: (*kind).into(),
                    name: None,
                });
            }
        }
        data
    }

    fn all(response: &TimelineResponse) -> Vec<Self> {
        response
            .data
            .iter()
            .map(|view| Self::new(view, &response.labels))
            .collect()
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskCommentData {
    id: Uuid,
    /// When it was written.
    at: DateTime<Utc>,
    #[schema(required = true)]
    author: Option<ResponsibleData>,
    #[schema(example = "A loja entrega na terça")]
    text: String,
    #[schema(required = true)]
    edited_at: Option<DateTime<Utc>>,
    /// Whether the caller is its author and may correct it.
    editable: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskCommentBody {
    data: TaskCommentData,
}

impl TaskCommentBody {
    fn new(response: &TimelineResponse) -> Result<Self, UseCaseError> {
        let entry = TimelineEntryData::all(response).pop();
        let (entry, comment) = entry
            .and_then(|mut entry| entry.comment.take().map(|comment| (entry, comment)))
            .ok_or(UseCaseError::NotFound("comment"))?;
        Ok(Self {
            data: TaskCommentData {
                id: entry.id,
                at: entry.at,
                author: entry.author,
                text: comment.text,
                edited_at: comment.edited_at,
                editable: comment.editable,
            },
        })
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskTimelineBody {
    data: Vec<TimelineEntryData>,
    /// What to send in `after` for the entries before these; `null` on the last page.
    #[schema(required = true)]
    next_cursor: Option<String>,
}

impl TaskTimelineBody {
    fn new(response: &TimelineResponse) -> Self {
        Self {
            data: TimelineEntryData::all(response),
            next_cursor: response
                .data
                .last()
                .filter(|_| response.more)
                .map(|view| cursor_text(&view.entry.cursor())),
        }
    }
}

fn cursor_text(cursor: &TimelineCursor) -> String {
    format!(
        "{}.{}.{}",
        cursor.at.timestamp_micros(),
        cursor.kind.as_str(),
        cursor.id
    )
}

fn cursor_of(text: &str) -> Option<TimelineCursor> {
    let mut parts = text.splitn(3, '.');
    let micros: i64 = parts.next()?.parse().ok()?;
    let kind = parts.next()?.parse().ok()?;
    let id = parts.next()?.parse().ok()?;
    if !(0..=LAST_INSTANT).contains(&micros) {
        return None;
    }
    Some(TimelineCursor {
        at: DateTime::from_timestamp_micros(micros)?,
        kind,
        id,
    })
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TaskTimelineQuery {
    /// The `next_cursor` of the page before.
    after: Option<String>,
    #[param(minimum = 1, maximum = 100, example = 30)]
    limit: Option<usize>,
}

fn timeline_request(task_id: Uuid, query: &TaskTimelineQuery) -> Option<GetTaskTimelineRequest> {
    let limit = query.limit.unwrap_or(PAGE);
    if !(1..=MAX_PAGE).contains(&limit) {
        return None;
    }
    let after = match query.after.as_deref() {
        Some(text) => Some(cursor_of(text)?),
        None => None,
    };
    Some(GetTaskTimelineRequest {
        task_id,
        after,
        limit,
    })
}

#[utoipa::path(
    get,
    path = "/tasks/{id}/timeline",
    operation_id = "tasks_task_timeline_list",
    tag = "tasks",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The task's id"), TaskTimelineQuery),
    responses(
        (status = 200, description = "The task's comments, observations, files sent and removed, and changes of status, newest first", body = TaskTimelineBody),
        (status = 400, description = "Malformed request, `after` or `limit` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:read`: a task he isn't responsible for or one that doesn't exist (`forbidden`)", body = ErrorBody),
        (status = 404, description = "With `task:read`, no such task in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn timeline(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<TaskTimelineQuery>,
) -> Response {
    let Some(request) = timeline_request(id, &query) else {
        return bad_query();
    };
    match usecases.get_task_timeline.handle(&actor, request).await {
        Ok(response) => Json(TaskTimelineBody::new(&response)).into_response(),
        Err(error) => error.into_response(),
    }
}

#[utoipa::path(
    get,
    path = "/tasks/{id}/comments/{comment_id}",
    operation_id = "tasks_task_comment_get",
    tag = "tasks",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The task's id"),
        ("comment_id" = Uuid, Path, description = "The comment's id"),
    ),
    responses(
        (status = 200, description = "The comment", body = TaskCommentBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:read` or `task:update`: a task he isn't responsible for or one that doesn't exist (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such comment in the task, or, with `task:read`, no such task in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath((id, comment_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<TaskCommentBody>, UseCaseError> {
    let response = usecases
        .get_task_comment
        .handle(
            &actor,
            GetTaskCommentRequest {
                task_id: id,
                comment_id,
            },
        )
        .await?;
    Ok(Json(TaskCommentBody::new(&response)?))
}

#[utoipa::path(
    post,
    path = "/tasks/{id}/comments",
    operation_id = "tasks_task_comment_register",
    tag = "tasks",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The task's id"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per comment, sent again with every retry of the same request. For 7 days, the same key and body answer the comment the first request saved, and save nothing"),
    ),
    request_body(content = RegisterTaskCommentBody, description = "The comment, up to 2,000 characters"),
    responses(
        (status = 200, description = "The same `Idempotency-Key`, task and body again: the comment the first request saved, as it is now; nothing is saved", body = TaskCommentBody),
        (status = 201, description = "The comment", body = TaskCommentBody),
        (status = 400, description = "Malformed request or `Idempotency-Key`, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:update`: a task he isn't responsible for (`forbidden`); an integration key", body = ErrorBody),
        (status = 404, description = "With `task:read` or `task:update`, no such task in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid text (`invalid`, with `field`), or the `Idempotency-Key` already saved a comment with another body (`idempotency_key_reused`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<RegisterTaskCommentBody>,
) -> Result<Response, UseCaseError> {
    let response = usecases
        .register_task_comment
        .handle(
            &actor,
            RegisterTaskCommentRequest {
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
    Ok((status, Json(TaskCommentBody::new(&response.entry)?)).into_response())
}

#[utoipa::path(
    patch,
    path = "/tasks/{id}/comments/{comment_id}",
    operation_id = "tasks_task_comment_update",
    tag = "tasks",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The task's id"),
        ("comment_id" = Uuid, Path, description = "The comment's id"),
    ),
    request_body(content = UpdateTaskCommentBody, description = "The corrected text; only its author sends it"),
    responses(
        (status = 200, description = "The comment", body = TaskCommentBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Someone else's comment, or a task he can no longer open (`forbidden`); an integration key", body = ErrorBody),
        (status = 404, description = "No such comment in the task, or, with `task:read` or `task:update`, no such task in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The comment was changed at the same time, or isn't what `seen_text` says (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid text (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath((id, comment_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<UpdateTaskCommentBody>,
) -> Result<Json<TaskCommentBody>, UseCaseError> {
    let response = usecases
        .update_task_comment
        .handle(
            &actor,
            UpdateTaskCommentRequest {
                task_id: id,
                comment_id,
                text: body.text,
                seen_text: body.seen_text,
            },
        )
        .await?;
    Ok(Json(TaskCommentBody::new(&response)?))
}
