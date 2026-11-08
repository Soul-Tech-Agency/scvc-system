use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{PersonRefBody, RefData, ResponsibleData, TasksState, area_ref, present, references};
use crate::application::usecases::labels::Labels;
use crate::application::usecases::sector::get::GetSectorRequest;
use crate::application::usecases::sector::list::ListSectorsRequest;
use crate::application::usecases::sector::register::RegisterSectorRequest;
use crate::application::usecases::sector::remove::RemoveSectorRequest;
use crate::application::usecases::sector::update::UpdateSectorRequest;
use crate::enterprise::entities::sector::Sector;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterSectorBody {
    area_id: Uuid,
    #[serde(default)]
    #[schema(example = "Barracão")]
    name: String,
    /// 0 to 3 people, `{kind, id}` (ADR 0021 Erratum 2); absent = none.
    caretakers: Option<Vec<PersonRefBody>>,
    /// Legacy: member ids, read as `member` references. Do not send with `caretakers`.
    caretaker_ids: Option<Vec<Uuid>>,
    #[schema(example = "Telhado, goteiras e sacos de adubo")]
    what_to_look_at: Option<String>,
    #[schema(minimum = 1, maximum = 365, example = 7)]
    frequency_days: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateSectorBody {
    area_id: Option<Uuid>,
    name: Option<String>,
    /// 0 to 3 people, `{kind, id}`; absent = unchanged, `[]` clears.
    caretakers: Option<Vec<PersonRefBody>>,
    /// Legacy: member ids, read as `member` references. Do not send with `caretakers`.
    caretaker_ids: Option<Vec<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    what_to_look_at: Option<Option<String>>,
    #[schema(minimum = 1, maximum = 365)]
    frequency_days: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SectorData {
    id: Uuid,
    area: RefData,
    #[schema(example = "Barracão")]
    name: String,
    /// Read-normalized, in stored order: one person once.
    caretakers: Vec<ResponsibleData>,
    #[schema(required = true)]
    what_to_look_at: Option<String>,
    frequency_days: i32,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl SectorData {
    fn new(sector: &Sector, labels: &Labels) -> Self {
        Self {
            id: sector.id(),
            area: area_ref(sector.area_id(), labels),
            name: sector.name().to_string(),
            caretakers: labels
                .caretakers(sector)
                .iter()
                .map(ResponsibleData::new)
                .collect(),
            what_to_look_at: sector.what_to_look_at().map(str::to_string),
            frequency_days: sector.frequency_days(),
            created_at: sector.created_at(),
            deleted_at: sector.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SectorBody {
    data: SectorData,
}

impl SectorBody {
    fn new(sector: &Sector, labels: &Labels) -> Self {
        Self {
            data: SectorData::new(sector, labels),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SectorListBody {
    data: Vec<SectorData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SectorListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    area_id: Option<Uuid>,
    #[param(example = "galinheiro")]
    search: Option<String>,
    include_removed: Option<bool>,
}

#[utoipa::path(
    post,
    path = "/sectors",
    operation_id = "tasks_sector_register",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterSectorBody,
    responses(
        (status = 201, description = "The sector, with its area and caretakers named", body = SectorBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sector:create` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "Another sector of the company has this name, in any case (`sector_name_in_use`), or its area was removed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`): no active area, both `caretakers` and `caretaker_ids`, a 4th caretaker, a caretaker who isn't a current member or employee of the company, or a frequency outside 1 to 365", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): TasksState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterSectorBody>,
) -> Result<(StatusCode, Json<SectorBody>), UseCaseError> {
    let response = usecases
        .register_sector
        .handle(
            &actor,
            RegisterSectorRequest {
                area_id: body.area_id,
                name: body.name,
                caretakers: references(body.caretakers),
                caretaker_ids: body.caretaker_ids,
                what_to_look_at: body.what_to_look_at,
                frequency_days: body.frequency_days,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(SectorBody::new(&response.data, &response.labels)),
    ))
}

#[utoipa::path(
    get,
    path = "/sectors",
    operation_id = "tasks_sector_list",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(SectorListQuery),
    responses(
        (status = 200, description = "The company's sectors not removed (the removed ones too with `include_removed=true`), by the area's name, the sector's name, then `id`; `search` looks in the name; any member reads them", body = SectorListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 422, description = "Invalid page or search (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): TasksState,
    actor: Actor,
    ApiQuery(query): ApiQuery<SectorListQuery>,
) -> Result<Json<SectorListBody>, UseCaseError> {
    let response = usecases
        .list_sectors
        .handle(
            &actor,
            ListSectorsRequest {
                page: query.page,
                per_page: query.per_page,
                area_id: query.area_id,
                search: query.search,
                include_removed: query.include_removed.unwrap_or(false),
            },
        )
        .await?;
    Ok(Json(SectorListBody {
        data: response
            .data
            .iter()
            .map(|sector| SectorData::new(sector, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/sectors/{id}",
    operation_id = "tasks_sector_get",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The sector's id")),
    responses(
        (status = 200, description = "The sector; any member reads it", body = SectorBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 404, description = "No such sector in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<SectorBody>, UseCaseError> {
    let response = usecases
        .get_sector
        .handle(&actor, GetSectorRequest { id })
        .await?;
    Ok(Json(SectorBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    patch,
    path = "/sectors/{id}",
    operation_id = "tasks_sector_update",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The sector's id")),
    request_body(
        content = UpdateSectorBody,
        description = "Only the fields that change; `what_to_look_at: null` clears it; any other field answers 400"
    ),
    responses(
        (status = 200, description = "The sector with the changes; its observations show under its new area", body = SectorBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sector:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such sector in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another sector of the company has this name (`sector_name_in_use`), or its area was removed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`): both `caretakers` and `caretaker_ids`, a 4th caretaker, an added caretaker who isn't a current member or employee of the company (a kept one may have left)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateSectorBody>,
) -> Result<Json<SectorBody>, UseCaseError> {
    let response = usecases
        .update_sector
        .handle(
            &actor,
            UpdateSectorRequest {
                id,
                area_id: body.area_id,
                name: body.name,
                caretakers: references(body.caretakers),
                caretaker_ids: body.caretaker_ids,
                what_to_look_at: body.what_to_look_at,
                frequency_days: body.frequency_days,
            },
        )
        .await?;
    Ok(Json(SectorBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    delete,
    path = "/sectors/{id}",
    operation_id = "tasks_sector_remove",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The sector's id")),
    responses(
        (status = 200, description = "The sector, removed: it leaves falta visitar and takes no new observations or tasks; the records that name it keep it", body = SectorBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sector:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such sector in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The sector was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<SectorBody>, UseCaseError> {
    let response = usecases
        .remove_sector
        .handle(&actor, RemoveSectorRequest { id })
        .await?;
    Ok(Json(SectorBody::new(&response.data, &response.labels)))
}
