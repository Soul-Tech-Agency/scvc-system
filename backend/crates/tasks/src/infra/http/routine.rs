#![allow(dead_code)]

use axum::Json;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{PersonKindData, PersonRefBody, RefData, ResponsibleData, present};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RecurrenceKindData {
    Daily,
    EveryNDays,
    Weekly,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecurrenceBody {
    kind: RecurrenceKindData,
    /// Only for `every_n_days`: from 2 to 365, counted from `start_date`.
    #[schema(example = 3)]
    every_days: Option<i32>,
    /// Only for `weekly`: at least one, from 1 (Monday) to 7 (Sunday).
    weekdays: Option<Vec<i32>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RecurrenceData {
    kind: RecurrenceKindData,
    #[schema(required = true, example = 3)]
    every_days: Option<i32>,
    /// From 1 (Monday) to 7 (Sunday), in order; empty unless `weekly`.
    weekdays: Vec<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RoutineItemBody {
    /// The id of an item the routine already has; without it, the item is new.
    id: Option<Uuid>,
    #[serde(default)]
    #[schema(example = "Ração")]
    text: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoutineItemData {
    id: Uuid,
    #[schema(example = "Ração")]
    text: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterRoutineBody {
    #[serde(default)]
    #[schema(example = "Tratar as galinhas")]
    title: String,
    area_id: Uuid,
    sector_id: Option<Uuid>,
    /// 1 to 10 people, `{kind, id}`, from `GET /tasks/people`.
    #[serde(default)]
    responsibles: Vec<PersonRefBody>,
    recurrence: RecurrenceBody,
    /// Today in Brasília when not sent.
    start_date: Option<NaiveDate>,
    /// 0 to 30, in order; absent = none.
    #[serde(default)]
    items: Vec<RoutineItemBody>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateRoutineBody {
    title: Option<String>,
    area_id: Option<Uuid>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    sector_id: Option<Option<Uuid>>,
    /// 1 to 10 people, `{kind, id}`; absent = unchanged.
    responsibles: Option<Vec<PersonRefBody>>,
    recurrence: Option<RecurrenceBody>,
    start_date: Option<NaiveDate>,
    /// The whole list, in order; absent = unchanged, `[]` clears.
    items: Option<Vec<RoutineItemBody>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoutineData {
    id: Uuid,
    #[schema(example = "Tratar as galinhas")]
    title: String,
    area: RefData,
    #[schema(required = true)]
    sector: Option<RefData>,
    responsibles: Vec<ResponsibleData>,
    recurrence: RecurrenceData,
    start_date: NaiveDate,
    items: Vec<RoutineItemData>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoutineBody {
    data: RoutineData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoutineListBody {
    data: Vec<RoutineData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RoutineListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    area_id: Option<Uuid>,
    sector_id: Option<Uuid>,
    responsible_kind: Option<PersonKindData>,
    responsible_id: Option<Uuid>,
    include_removed: Option<bool>,
}

#[utoipa::path(
    post,
    path = "/routines",
    operation_id = "tasks_routine_register",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per routine, sent again with every retry of the same request. For 7 days, the same key and body answer the routine the first request saved, and save nothing")),
    request_body = RegisterRoutineBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the routine the first request saved, as it is now; nothing is saved", body = RoutineBody),
        (status = 201, description = "The routine; today's run is already made when it is due today", body = RoutineBody),
        (status = 400, description = "Malformed request, an unknown field or a malformed `Idempotency-Key` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `routine:create` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "Its area or sector was removed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`): no title, no active area, a sector not active in it, no responsible or more than 10, one who isn't a current member or employee of the company, `every_days` outside 2 to 365, no `weekdays`, more than 30 `items`, or an item without text (`items.{n}.text`, from 0); the `Idempotency-Key` was already used in another request, or in one the caller can't read (`idempotency_key_reused`), or its routine was removed (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    actor: Actor,
    IdempotentJson(_, _): IdempotentJson<RegisterRoutineBody>,
) -> Result<(StatusCode, Json<RoutineBody>), UseCaseError> {
    actor.require("routine:create")?;
    Err(UseCaseError::NotFound("routine"))
}

#[utoipa::path(
    get,
    path = "/routines",
    operation_id = "tasks_routine_list",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(RoutineListQuery),
    responses(
        (status = 200, description = "The company's routines not removed (the removed ones too with `include_removed=true`), by title, then `id`; `responsible_id` is a user's id, which also finds the employee linked to him, or an employee's with `responsible_kind=employee`", body = RoutineListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `routine:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    actor: Actor,
    ApiQuery(query): ApiQuery<RoutineListQuery>,
) -> Result<Json<RoutineListBody>, UseCaseError> {
    actor.require("routine:read")?;
    let page = PageRequest::new(query.page, query.per_page)?;
    Ok(Json(RoutineListBody {
        data: Vec::new(),
        meta: PageMeta::new(&page, 0),
    }))
}

#[utoipa::path(
    get,
    path = "/routines/{id}",
    operation_id = "tasks_routine_get",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The routine's id")),
    responses(
        (status = 200, description = "The routine", body = RoutineBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `routine:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such routine in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    actor: Actor,
    ApiPath(_): ApiPath<Uuid>,
) -> Result<Json<RoutineBody>, UseCaseError> {
    actor.require("routine:read")?;
    Err(UseCaseError::NotFound("routine"))
}

#[utoipa::path(
    patch,
    path = "/routines/{id}",
    operation_id = "tasks_routine_update",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The routine's id")),
    request_body(
        content = UpdateRoutineBody,
        description = "Only the fields that change; `sector_id: null` clears it; any other field answers 400"
    ),
    responses(
        (status = 200, description = "The routine with the changes, which apply from tomorrow: the runs up to today stay as the routine was", body = RoutineBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `routine:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such routine in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The routine was changed, or its area or sector removed, at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`), as in the register; an added responsible must be a current member or employee (a kept one may have left), and an item's `id` must be one of the routine's (`items`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    actor: Actor,
    ApiPath(_): ApiPath<Uuid>,
    ApiJson(_): ApiJson<UpdateRoutineBody>,
) -> Result<Json<RoutineBody>, UseCaseError> {
    actor.require("routine:update")?;
    Err(UseCaseError::NotFound("routine"))
}

#[utoipa::path(
    delete,
    path = "/routines/{id}",
    operation_id = "tasks_routine_remove",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The routine's id")),
    responses(
        (status = 200, description = "The routine, removed: it makes no more runs, and the runs already made stay", body = RoutineBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `routine:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such routine in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The routine was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    actor: Actor,
    ApiPath(_): ApiPath<Uuid>,
) -> Result<Json<RoutineBody>, UseCaseError> {
    actor.require("routine:delete")?;
    Err(UseCaseError::NotFound("routine"))
}
