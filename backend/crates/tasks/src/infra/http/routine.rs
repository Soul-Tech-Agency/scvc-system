use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{
    PersonKindData, PersonRefBody, RecurrenceKindData, RefData, ResponsibleData, TasksState,
    area_ref, created_or, present, references, sector_ref,
};
use crate::application::usecases::labels::Labels;
use crate::application::usecases::routine::SentRecurrence;
use crate::application::usecases::routine::get::GetRoutineRequest;
use crate::application::usecases::routine::list::ListRoutinesRequest;
use crate::application::usecases::routine::register::RegisterRoutineRequest;
use crate::application::usecases::routine::remove::RemoveRoutineRequest;
use crate::application::usecases::routine::update::UpdateRoutineRequest;
use crate::enterprise::entities::routine::{ItemInput, Routine};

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

impl From<RecurrenceBody> for SentRecurrence {
    fn from(body: RecurrenceBody) -> Self {
        Self {
            kind: body.kind.into(),
            every_days: body.every_days,
            weekdays: body.weekdays.unwrap_or_default(),
        }
    }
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

impl From<RoutineItemBody> for ItemInput {
    fn from(body: RoutineItemBody) -> Self {
        Self {
            id: body.id,
            text: body.text,
        }
    }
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

impl RoutineData {
    fn new(routine: &Routine, labels: &Labels) -> Self {
        let recurrence = routine.recurrence();
        Self {
            id: routine.id(),
            title: routine.title().to_string(),
            area: area_ref(routine.area_id(), labels),
            sector: routine
                .sector_id()
                .map(|sector_id| sector_ref(sector_id, labels)),
            responsibles: labels
                .people_of(routine.responsibles())
                .iter()
                .map(ResponsibleData::new)
                .collect(),
            recurrence: RecurrenceData {
                kind: recurrence.kind().into(),
                every_days: recurrence.every_days(),
                weekdays: recurrence.weekdays().to_vec(),
            },
            start_date: routine.start_date(),
            items: routine
                .items()
                .iter()
                .map(|item| RoutineItemData {
                    id: item.id,
                    text: item.text.clone(),
                })
                .collect(),
            created_at: routine.created_at(),
            deleted_at: routine.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoutineBody {
    data: RoutineData,
}

impl RoutineBody {
    fn new(routine: &Routine, labels: &Labels) -> Self {
        Self {
            data: RoutineData::new(routine, labels),
        }
    }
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
        (status = 422, description = "Invalid data (`invalid`, with `field`): no title, no active area, a sector not active in it, no responsible or more than 10, one who isn't a current member or employee of the company, `every_days` outside 2 to 365, no `weekdays`, more than 30 `items`, or an item without text (`items.{n}.text`, from 0); the company already has 200 active routines (`routine_limit`); the `Idempotency-Key` was already used in another request, or in one the caller can't read (`idempotency_key_reused`), or its routine was removed (`idempotency_record_removed`)", body = ErrorBody),
        (status = 429, description = "More than 120 observations and routines registered by this user or key in 10 minutes (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): TasksState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterRoutineBody>,
) -> Result<(StatusCode, Json<RoutineBody>), UseCaseError> {
    let response = usecases
        .register_routine
        .handle(
            &actor,
            RegisterRoutineRequest {
                title: body.title,
                area_id: body.area_id,
                sector_id: body.sector_id,
                responsibles: body.responsibles.into_iter().map(Into::into).collect(),
                recurrence: body.recurrence.into(),
                start_date: body.start_date,
                items: body.items.into_iter().map(Into::into).collect(),
                retry,
            },
        )
        .await?;
    Ok((
        created_or(response.replayed),
        Json(RoutineBody::new(&response.data, &response.labels)),
    ))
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
    State(usecases): TasksState,
    actor: Actor,
    ApiQuery(query): ApiQuery<RoutineListQuery>,
) -> Result<Json<RoutineListBody>, UseCaseError> {
    let response = usecases
        .list_routines
        .handle(
            &actor,
            ListRoutinesRequest {
                page: query.page,
                per_page: query.per_page,
                area_id: query.area_id,
                sector_id: query.sector_id,
                responsible_id: query.responsible_id,
                responsible_employee: query.responsible_kind == Some(PersonKindData::Employee),
                include_removed: query.include_removed.unwrap_or(false),
            },
        )
        .await?;
    Ok(Json(RoutineListBody {
        data: response
            .data
            .iter()
            .map(|routine| RoutineData::new(routine, &response.labels))
            .collect(),
        meta: response.meta,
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
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<RoutineBody>, UseCaseError> {
    let response = usecases
        .get_routine
        .handle(&actor, GetRoutineRequest { id })
        .await?;
    Ok(Json(RoutineBody::new(&response.data, &response.labels)))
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
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateRoutineBody>,
) -> Result<Json<RoutineBody>, UseCaseError> {
    let response = usecases
        .update_routine
        .handle(
            &actor,
            UpdateRoutineRequest {
                id,
                title: body.title,
                area_id: body.area_id,
                sector_id: body.sector_id,
                responsibles: references(body.responsibles),
                recurrence: body.recurrence.map(Into::into),
                start_date: body.start_date,
                items: body
                    .items
                    .map(|items| items.into_iter().map(Into::into).collect()),
            },
        )
        .await?;
    Ok(Json(RoutineBody::new(&response.data, &response.labels)))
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
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<RoutineBody>, UseCaseError> {
    let response = usecases
        .remove_routine
        .handle(&actor, RemoveRoutineRequest { id })
        .await?;
    Ok(Json(RoutineBody::new(&response.data, &response.labels)))
}
