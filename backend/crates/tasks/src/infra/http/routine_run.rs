#![allow(dead_code)]

use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{PersonData, PersonKindData, RefData, ResponsibleData};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunStatusData {
    Pending,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunSituationData {
    Pending,
    NotDone,
    Done,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunItemData {
    item_id: Uuid,
    #[schema(example = "Ração")]
    text: String,
    /// `false` until the run is concluded.
    checked: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoutineRunData {
    id: Uuid,
    routine_id: Uuid,
    day: NaiveDate,
    /// This and the fields down to `items` are the routine's when the run was made.
    #[schema(example = "Tratar as galinhas")]
    title: String,
    area: RefData,
    #[schema(required = true)]
    sector: Option<RefData>,
    responsibles: Vec<ResponsibleData>,
    items: Vec<RunItemData>,
    status: RunStatusData,
    /// Não feita: still pending after its day.
    not_done: bool,
    /// Concluded after its day.
    late: bool,
    #[schema(required = true)]
    concluded_by: Option<PersonData>,
    #[schema(required = true)]
    concluded_at: Option<DateTime<Utc>>,
    caller_is_responsible: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoutineRunBody {
    data: RoutineRunData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoutineRunListBody {
    data: Vec<RoutineRunData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConcludeRoutineRunBody {
    /// The `item_id` of each item done; the others stay unchecked.
    checked_item_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RoutineRunListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    routine_id: Option<Uuid>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    status: Option<RunSituationData>,
    responsible_kind: Option<PersonKindData>,
    responsible_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MyRoutineRunsQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

fn no_runs(
    page: Option<u32>,
    per_page: Option<u32>,
) -> Result<Json<RoutineRunListBody>, UseCaseError> {
    let page = PageRequest::new(page, per_page)?;
    Ok(Json(RoutineRunListBody {
        data: Vec::new(),
        meta: PageMeta::new(&page, 0),
    }))
}

#[utoipa::path(
    get,
    path = "/routine-runs",
    operation_id = "tasks_routine_run_list",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(RoutineRunListQuery),
    responses(
        (status = 200, description = "The runs of the company's routines, the removed ones included, by `day` descending, title, then `id`; `from` and `to` are on `day`; `status` is `pending` (of today), `not_done` (of a past day) or `done`; `responsible_id` as in the list of routines", body = RoutineRunListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `routine:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    actor: Actor,
    ApiQuery(query): ApiQuery<RoutineRunListQuery>,
) -> Result<Json<RoutineRunListBody>, UseCaseError> {
    actor.require("routine:read")?;
    no_runs(query.page, query.per_page)
}

#[utoipa::path(
    get,
    path = "/routine-runs/mine",
    operation_id = "tasks_routine_run_list_mine",
    tag = "tasks",
    security(("session" = [])),
    params(MyRoutineRunsQuery),
    responses(
        (status = 200, description = "Hoje: today's runs, in Brasília, that have the calling user among their responsibles, concluded or not, by title, then `id`", body = RoutineRunListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "An integration key has no runs of its own (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list_mine(
    actor: Actor,
    ApiQuery(query): ApiQuery<MyRoutineRunsQuery>,
) -> Result<Json<RoutineRunListBody>, UseCaseError> {
    actor.caller().require_user()?;
    no_runs(query.page, query.per_page)
}

#[utoipa::path(
    get,
    path = "/routine-runs/{id}",
    operation_id = "tasks_routine_run_get",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The run's id")),
    responses(
        (status = 200, description = "The run", body = RoutineRunBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `routine:read`: not its responsible, or one that doesn't exist (`forbidden`)", body = ErrorBody),
        (status = 404, description = "With `routine:read`, no such run in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    actor: Actor,
    ApiPath(_): ApiPath<Uuid>,
) -> Result<Json<RoutineRunBody>, UseCaseError> {
    actor.require("routine:read")?;
    Err(UseCaseError::NotFound("routine_run"))
}

#[utoipa::path(
    post,
    path = "/routine-runs/{id}/conclude",
    operation_id = "tasks_routine_run_conclude",
    tag = "tasks",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The run's id")),
    request_body = ConcludeRoutineRunBody,
    responses(
        (status = 200, description = "The run, concluded now by the calling user; a past day's run too", body = RoutineRunBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `routine:update`: not its responsible, or one that doesn't exist; or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "With `routine:update`, no such run in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The run was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "An id that isn't of its items (`invalid`, on `checked_item_ids`), or it was already concluded (`run_concluded`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn conclude(
    actor: Actor,
    ApiPath(_): ApiPath<Uuid>,
    ApiJson(_): ApiJson<ConcludeRoutineRunBody>,
) -> Result<Json<RoutineRunBody>, UseCaseError> {
    actor.caller().require_user()?;
    actor.require("routine:update")?;
    Err(UseCaseError::NotFound("routine_run"))
}
