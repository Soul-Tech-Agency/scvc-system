use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{
    PersonData, PersonKindData, PersonRefBody, PriorityData, RefData, ResponsibleData,
    TaskSituationData, TaskStatusData, TasksState, area_ref, bad_query, created_or, parsed,
    parsed_enum, present, references, sector_ref,
};
use crate::application::repositories::traits::task_repository::TaskNotice;
use crate::application::usecases::labels::Labels;
use crate::application::usecases::people::{ListPeopleRequest, PickablePerson};
use crate::application::usecases::task::change_status::ChangeTaskStatusRequest;
use crate::application::usecases::task::get::GetTaskRequest;
use crate::application::usecases::task::list::ListTasksRequest;
use crate::application::usecases::task::list_mine::ListMyTasksRequest;
use crate::application::usecases::task::notice::GetTaskNoticeRequest;
use crate::application::usecases::task::register::RegisterTaskRequest;
use crate::application::usecases::task::seen::MarkTaskSeenRequest;
use crate::application::usecases::task::summary::{SummarizeTasksRequest, TaskSummary};
use crate::application::usecases::task::update::UpdateTaskRequest;
use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::figures::Figures;
use crate::enterprise::value_objects::task_origin::TaskOrigin;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterTaskBody {
    #[serde(default)]
    #[schema(example = "Trocar lâmpada da moega")]
    title: String,
    description: Option<String>,
    notes: Option<String>,
    area_id: Uuid,
    sector_id: Option<Uuid>,
    requester_id: Option<Uuid>,
    responsibles: Option<Vec<PersonRefBody>>,
    responsible_ids: Option<Vec<Uuid>>,
    priority: Option<PriorityData>,
    deadline: Option<NaiveDate>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateTaskBody {
    title: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    description: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    notes: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    area_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    sector_id: Option<Option<Uuid>>,
    requester_id: Option<Uuid>,
    responsibles: Option<Vec<PersonRefBody>>,
    responsible_ids: Option<Vec<Uuid>>,
    priority: Option<PriorityData>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<NaiveDate>)]
    deadline: Option<Option<NaiveDate>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ChangeTaskStatusBody {
    status: TaskStatusData,
    concluded_on: Option<NaiveDate>,
    #[schema(example = "Pedido em duplicidade")]
    reason: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskOriginData {
    #[schema(example = "manual")]
    kind: String,
    #[schema(required = true)]
    observation_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskData {
    id: Uuid,
    number: i64,
    #[schema(example = "Trocar lâmpada da moega")]
    title: String,
    #[schema(required = true)]
    description: Option<String>,
    #[schema(required = true)]
    notes: Option<String>,
    #[schema(required = true)]
    area: Option<RefData>,
    #[schema(required = true)]
    sector: Option<RefData>,
    requester: PersonData,
    responsibles: Vec<ResponsibleData>,
    caller_is_responsible: bool,
    /// Someone else gave the caller this open task and he hasn't opened it (`POST /tasks/{id}/seen`).
    is_new: bool,
    priority: PriorityData,
    #[schema(required = true)]
    deadline: Option<NaiveDate>,
    status: TaskStatusData,
    #[schema(required = true)]
    concluded_on: Option<NaiveDate>,
    #[schema(required = true)]
    cancel_reason: Option<String>,
    #[schema(required = true)]
    situation: Option<TaskSituationData>,
    #[schema(required = true)]
    days_late: Option<i64>,
    origin: TaskOriginData,
    created_at: DateTime<Utc>,
}

impl TaskData {
    fn new(task: &Task, labels: &Labels) -> Self {
        let reading = task.reading(labels.today());
        Self {
            id: task.id(),
            number: task.number(),
            title: task.title().to_string(),
            description: task.description().map(str::to_string),
            notes: task.notes().map(str::to_string),
            area: task.area_id().map(|area_id| area_ref(area_id, labels)),
            sector: task
                .sector_id()
                .map(|sector_id| sector_ref(sector_id, labels)),
            requester: PersonData::new(task.requester_id(), labels),
            responsibles: ResponsibleData::of(task, labels),
            caller_is_responsible: labels.caller_is_responsible(task),
            is_new: labels.is_new(task),
            priority: task.priority().into(),
            deadline: task.deadline(),
            status: task.status().into(),
            concluded_on: task.concluded_on(),
            cancel_reason: task.cancel_reason().map(str::to_string),
            situation: reading.map(|reading| reading.situation.into()),
            days_late: reading.and_then(|reading| reading.days_late),
            origin: TaskOriginData {
                kind: task.origin().kind().to_string(),
                observation_id: match task.origin() {
                    TaskOrigin::Manual => None,
                    TaskOrigin::Observation(id) => Some(id),
                },
            },
            created_at: task.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskBody {
    data: TaskData,
}

impl TaskBody {
    fn new(task: &Task, labels: &Labels) -> Self {
        Self {
            data: TaskData::new(task, labels),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskListBody {
    data: Vec<TaskData>,
    meta: PageMeta,
}

impl TaskListBody {
    fn new(tasks: &[Task], meta: PageMeta, labels: &Labels) -> Self {
        Self {
            data: tasks
                .iter()
                .map(|task| TaskData::new(task, labels))
                .collect(),
            meta,
        }
    }
}

#[derive(Debug, Default, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TaskListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(explode, style = Form)]
    status: Option<Vec<TaskStatusData>>,
    situation: Option<TaskSituationData>,
    area_id: Option<Uuid>,
    without_area: Option<bool>,
    sector_id: Option<Uuid>,
    responsible_kind: Option<PersonKindData>,
    responsible_id: Option<Uuid>,
    requester_id: Option<Uuid>,
    priority: Option<PriorityData>,
    former_responsible: Option<bool>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    #[param(example = "lâmpada")]
    search: Option<String>,
}

impl TaskListQuery {
    fn from_pairs(pairs: Vec<(String, String)>) -> Option<Self> {
        let mut query = Self::default();
        for (key, value) in pairs {
            match key.as_str() {
                "page" => query.page = Some(parsed(&value)?),
                "per_page" => query.per_page = Some(parsed(&value)?),
                "status" => query
                    .status
                    .get_or_insert_with(Vec::new)
                    .push(parsed_enum(&value)?),
                "situation" => query.situation = Some(parsed_enum(&value)?),
                "area_id" => query.area_id = Some(parsed(&value)?),
                "without_area" => query.without_area = Some(parsed(&value)?),
                "sector_id" => query.sector_id = Some(parsed(&value)?),
                "responsible_kind" => query.responsible_kind = Some(parsed_enum(&value)?),
                "responsible_id" => query.responsible_id = Some(parsed(&value)?),
                "requester_id" => query.requester_id = Some(parsed(&value)?),
                "priority" => query.priority = Some(parsed_enum(&value)?),
                "former_responsible" => query.former_responsible = Some(parsed(&value)?),
                "from" => query.from = Some(parsed(&value)?),
                "to" => query.to = Some(parsed(&value)?),
                "search" => query.search = Some(value),
                _ => {}
            }
        }
        Some(query)
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MyTasksQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskNoticeData {
    new: i64,
    due_today: i64,
    overdue: i64,
    /// Each task once, even when it is new and late.
    total: i64,
}

impl From<TaskNotice> for TaskNoticeData {
    fn from(notice: TaskNotice) -> Self {
        Self {
            new: notice.new,
            due_today: notice.due_today,
            overdue: notice.overdue,
            total: notice.total,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskNoticeBody {
    data: TaskNoticeData,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SummaryQuery {
    #[param(example = "2026-10")]
    month: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FiguresData {
    open: i64,
    overdue: i64,
    due_today: i64,
    created_in_month: i64,
    concluded_in_month: i64,
    #[schema(required = true, example = 83)]
    on_time_percent: Option<i64>,
}

impl From<&Figures> for FiguresData {
    fn from(figures: &Figures) -> Self {
        Self {
            open: figures.open,
            overdue: figures.overdue,
            due_today: figures.due_today,
            created_in_month: figures.created_in_month,
            concluded_in_month: figures.concluded_in_month,
            on_time_percent: figures.on_time_percent(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ResponsibleFiguresData {
    kind: PersonKindData,
    id: Uuid,
    #[schema(required = true)]
    user_id: Option<Uuid>,
    #[schema(required = true, example = "João")]
    name: Option<String>,
    member: bool,
    access: bool,
    #[schema(example = "active")]
    status: String,
    figures: FiguresData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AreaFiguresData {
    /// `null`, as the name, on the line of the tasks without an area.
    #[schema(required = true)]
    id: Option<Uuid>,
    #[schema(required = true, example = "Silos e Armazenagem")]
    name: Option<String>,
    figures: FiguresData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskSummaryData {
    #[schema(example = "2026-10")]
    month: String,
    total: FiguresData,
    responsibles: Vec<ResponsibleFiguresData>,
    areas: Vec<AreaFiguresData>,
}

impl TaskSummaryData {
    fn new(summary: &TaskSummary, labels: &Labels) -> Self {
        Self {
            month: summary.month.text(),
            total: (&summary.total).into(),
            responsibles: summary
                .responsibles
                .iter()
                .map(|(person, figures)| {
                    let person = ResponsibleData::new(&labels.responsible(*person));
                    ResponsibleFiguresData {
                        kind: person.kind,
                        id: person.id,
                        user_id: person.user_id,
                        name: person.name,
                        member: person.member,
                        access: person.access,
                        status: person.status,
                        figures: figures.into(),
                    }
                })
                .collect(),
            areas: summary
                .areas
                .iter()
                .map(|(area_id, figures)| AreaFiguresData {
                    id: *area_id,
                    name: area_id.map(|area_id| area_ref(area_id, labels).name),
                    figures: figures.into(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskSummaryBody {
    data: TaskSummaryData,
}

#[utoipa::path(
    post,
    path = "/tasks",
    operation_id = "tasks_task_register",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per task, sent again with every retry of the same request. For 7 days, the same key and body answer the task the first request saved, and save nothing")),
    request_body = RegisterTaskBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the task the first request saved, as it is now; nothing is saved", body = TaskBody),
        (status = 201, description = "The task, A fazer, with the company's next number; the requester is the calling user unless sent (an integration key must send it); the priority is `medium` unless sent", body = TaskBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `task:create` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "Another task took the number at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`): no title, no responsible or more than 10, a requester or responsible who isn't a member, a removed area, or a sector not active in the area; the `Idempotency-Key` was already used in another request, or in one the caller can't read (`idempotency_key_reused`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): TasksState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterTaskBody>,
) -> Result<(StatusCode, Json<TaskBody>), UseCaseError> {
    let response = usecases
        .register_task
        .handle(
            &actor,
            RegisterTaskRequest {
                title: body.title,
                description: body.description,
                notes: body.notes,
                area_id: body.area_id,
                sector_id: body.sector_id,
                requester_id: body.requester_id,
                responsibles: references(body.responsibles),
                responsible_ids: body.responsible_ids,
                priority: body.priority.map(Into::into),
                deadline: body.deadline,
                retry,
            },
        )
        .await?;
    Ok((
        created_or(response.replayed),
        Json(TaskBody::new(&response.data, &response.labels)),
    ))
}

#[utoipa::path(
    get,
    path = "/tasks",
    operation_id = "tasks_task_list",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(TaskListQuery),
    responses(
        (status = 200, description = "The company's tasks by `number` descending; `status` repeats; `situation` is computed with today in Brasília time; `former_responsible=true` keeps the tasks with a responsible no longer a member; `without_area=true` keeps the tasks without an area; `from` and `to` are on the created date; `search` is the number or a part of the title", body = TaskListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `task:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or search (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
#[allow(clippy::result_large_err)]
pub async fn list(
    State(usecases): TasksState,
    actor: Actor,
    ApiQuery(pairs): ApiQuery<Vec<(String, String)>>,
) -> Result<Json<TaskListBody>, Response> {
    let query = TaskListQuery::from_pairs(pairs).ok_or_else(bad_query)?;
    let response = usecases
        .list_tasks
        .handle(
            &actor,
            ListTasksRequest {
                page: query.page,
                per_page: query.per_page,
                statuses: query
                    .status
                    .unwrap_or_default()
                    .into_iter()
                    .map(Into::into)
                    .collect(),
                situation: query.situation.map(Into::into),
                area_id: query.area_id,
                without_area: query.without_area.unwrap_or(false),
                sector_id: query.sector_id,
                responsible_id: query.responsible_id,
                responsible_employee: query.responsible_kind == Some(PersonKindData::Employee),
                requester_id: query.requester_id,
                priority: query.priority.map(Into::into),
                former_responsible: query.former_responsible.unwrap_or(false),
                from: query.from,
                to: query.to,
                search: query.search,
            },
        )
        .await
        .map_err(IntoResponse::into_response)?;
    Ok(Json(TaskListBody::new(
        &response.data,
        response.meta,
        &response.labels,
    )))
}

#[utoipa::path(
    get,
    path = "/tasks/mine",
    operation_id = "tasks_task_list_mine",
    tag = "tasks",
    security(("session" = [])),
    params(MyTasksQuery),
    responses(
        (status = 200, description = "Minhas tarefas: the calling user's open tasks (he is among the responsibles), Atrasada first (most days late first), then Vence hoje, then Em dia (nearest deadline first), then those without a deadline; within each, `high` before `medium` before `low`, then `number`", body = TaskListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "An integration key has no tasks of its own (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list_mine(
    State(usecases): TasksState,
    actor: Actor,
    ApiQuery(query): ApiQuery<MyTasksQuery>,
) -> Result<Json<TaskListBody>, UseCaseError> {
    let response = usecases
        .list_my_tasks
        .handle(
            &actor,
            ListMyTasksRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(TaskListBody::new(
        &response.data,
        response.meta,
        &response.labels,
    )))
}

#[utoipa::path(
    get,
    path = "/tasks/mine/notice",
    operation_id = "tasks_task_notice",
    tag = "tasks",
    security(("session" = [])),
    responses(
        (status = 200, description = "How many of the calling user's open tasks are new (someone else gave him the task and he hasn't opened it), due today, and overdue, with today in Brasília time; `total` counts each task once", body = TaskNoticeBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "An integration key has no tasks of its own (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn notice(
    State(usecases): TasksState,
    actor: Actor,
) -> Result<Json<TaskNoticeBody>, UseCaseError> {
    let response = usecases
        .get_task_notice
        .handle(&actor, GetTaskNoticeRequest)
        .await?;
    Ok(Json(TaskNoticeBody {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    get,
    path = "/tasks/summary",
    operation_id = "tasks_task_summary",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(SummaryQuery),
    responses(
        (status = 200, description = "The month's summary (the current month in Brasília by default) for the whole company, per responsible (by name), and per area (by name, the tasks without an area last, with `id` and `name` `null`), removed areas and members who left included while they have tasks in the figures; `open`, `overdue`, and `due_today` are as of now; `on_time_percent` is `null` without tasks concluded in the month with a deadline", body = TaskSummaryBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `task:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "A month not in the form `AAAA-MM` (`invalid`, on `month`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn summary(
    State(usecases): TasksState,
    actor: Actor,
    ApiQuery(query): ApiQuery<SummaryQuery>,
) -> Result<Json<TaskSummaryBody>, UseCaseError> {
    let response = usecases
        .summarize_tasks
        .handle(&actor, SummarizeTasksRequest { month: query.month })
        .await?;
    Ok(Json(TaskSummaryBody {
        data: TaskSummaryData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    get,
    path = "/tasks/{id}",
    operation_id = "tasks_task_get",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The task's id")),
    responses(
        (status = 200, description = "The task, with its situation and days late computed with today in Brasília time", body = TaskBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:read`, a task he isn't responsible for, or one that doesn't exist (`forbidden`)", body = ErrorBody),
        (status = 404, description = "With `task:read`, no such task in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TaskBody>, UseCaseError> {
    let response = usecases
        .get_task
        .handle(&actor, GetTaskRequest { id })
        .await?;
    Ok(Json(TaskBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    patch,
    path = "/tasks/{id}",
    operation_id = "tasks_task_update",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The task's id")),
    request_body(
        content = UpdateTaskBody,
        description = "Only the fields that change; `null` clears `description`, `notes`, `sector_id`, and `deadline`, and is refused on `area_id`; any other field answers 400; the status changes only through `POST /tasks/{id}/status`"
    ),
    responses(
        (status = 200, description = "The task with the changes", body = TaskBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `task:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such task in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The task was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`): a new requester or responsible who isn't a member, a removed or `null` area, or a sector not active in the area", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateTaskBody>,
) -> Result<Json<TaskBody>, UseCaseError> {
    let response = usecases
        .update_task
        .handle(
            &actor,
            UpdateTaskRequest {
                id,
                title: body.title,
                description: body.description,
                notes: body.notes,
                area_id: body.area_id,
                sector_id: body.sector_id,
                requester_id: body.requester_id,
                responsibles: references(body.responsibles),
                responsible_ids: body.responsible_ids,
                priority: body.priority.map(Into::into),
                deadline: body.deadline,
            },
        )
        .await?;
    Ok(Json(TaskBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    post,
    path = "/tasks/{id}/status",
    operation_id = "tasks_task_change_status",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The task's id")),
    request_body(
        content = ChangeTaskStatusBody,
        description = "The new status; `concluded_on` only to conclude (today when not sent), `reason` only to cancel (required then)"
    ),
    responses(
        (status = 200, description = "The task in its new status; the same status changes nothing", body = TaskBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:update`: a task he isn't responsible for, one that doesn't exist, or canceling or reopening (`forbidden`)", body = ErrorBody),
        (status = 404, description = "With `task:update`, no such task in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The task was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A concluded task can't be canceled before it is reopened (`task_concluded`), or invalid data (`invalid`, with `field`): a future `concluded_on`, a cancel without `reason`, a date or reason sent for another status, or concluding a canceled task", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn change_status(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ChangeTaskStatusBody>,
) -> Result<Json<TaskBody>, UseCaseError> {
    let response = usecases
        .change_task_status
        .handle(
            &actor,
            ChangeTaskStatusRequest {
                id,
                status: body.status.into(),
                concluded_on: body.concluded_on,
                reason: body.reason,
            },
        )
        .await?;
    Ok(Json(TaskBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    post,
    path = "/tasks/{id}/seen",
    operation_id = "tasks_task_seen",
    tag = "tasks",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The task's id")),
    responses(
        (status = 204, description = "The task is no longer new to the calling user; nothing changes when it wasn't, or when he isn't responsible for it"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:read`, a task he isn't responsible for, or one that doesn't exist (`forbidden`); an integration key", body = ErrorBody),
        (status = 404, description = "With `task:read`, no such task in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn seen(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .mark_task_seen
        .handle(&actor, MarkTaskSeenRequest { id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PeopleQuery {
    #[param(example = "luiz")]
    search: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PickablePersonData {
    kind: PersonKindData,
    id: Uuid,
    #[schema(example = "Luiz")]
    name: String,
    access: bool,
}

impl From<&PickablePerson> for PickablePersonData {
    fn from(person: &PickablePerson) -> Self {
        Self {
            kind: match person.person {
                crate::enterprise::value_objects::person_ref::PersonRef::Member(_) => {
                    PersonKindData::Member
                }
                crate::enterprise::value_objects::person_ref::PersonRef::Employee(_) => {
                    PersonKindData::Employee
                }
            },
            id: person.person.id(),
            name: person.name.clone(),
            access: person.access,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PeopleBody {
    data: Vec<PickablePersonData>,
}

#[utoipa::path(
    get,
    path = "/tasks/people",
    operation_id = "tasks_task_people",
    tag = "tasks",
    security(("session" = [])),
    params(PeopleQuery),
    responses(
        (status = 200, description = "The people who can be named as responsible: the company's members (minus those linked to a current employee) and every current employee, ordered by name; `access` is false for an employee without a login. Only `kind`, `id`, `name` and `access`; any member may read it", body = PeopleBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "An integration key (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid search (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn people(
    State(usecases): TasksState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PeopleQuery>,
) -> Result<Json<PeopleBody>, UseCaseError> {
    let response = usecases
        .list_people
        .handle(
            &actor,
            ListPeopleRequest {
                search: query.search,
            },
        )
        .await?;
    Ok(Json(PeopleBody {
        data: response.data.iter().map(Into::into).collect(),
    }))
}
