use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::TasksState;
use crate::application::usecases::area::get::GetAreaRequest;
use crate::application::usecases::area::list::ListAreasRequest;
use crate::application::usecases::area::register::RegisterAreaRequest;
use crate::application::usecases::area::remove::RemoveAreaRequest;
use crate::application::usecases::area::update::UpdateAreaRequest;
use crate::enterprise::entities::area::Area;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterAreaBody {
    #[serde(default)]
    #[schema(example = "Silos e Armazenagem")]
    name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateAreaBody {
    #[schema(example = "Balança e Recepção")]
    name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AreaData {
    id: Uuid,
    #[schema(example = "Silos e Armazenagem")]
    name: String,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Area> for AreaData {
    fn from(area: &Area) -> Self {
        Self {
            id: area.id(),
            name: area.name().to_string(),
            created_at: area.created_at(),
            deleted_at: area.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AreaBody {
    data: AreaData,
}

impl AreaBody {
    fn new(area: &Area) -> Self {
        Self { data: area.into() }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AreaListBody {
    data: Vec<AreaData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AreaListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    include_removed: Option<bool>,
}

#[utoipa::path(
    post,
    path = "/areas",
    operation_id = "tasks_area_register",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterAreaBody,
    responses(
        (status = 201, description = "The area", body = AreaBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sector:create` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "Another area of the company has this name, in any case (`area_name_in_use`), or one was registered at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): TasksState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterAreaBody>,
) -> Result<(StatusCode, Json<AreaBody>), UseCaseError> {
    let response = usecases
        .register_area
        .handle(&actor, RegisterAreaRequest { name: body.name })
        .await?;
    Ok((StatusCode::CREATED, Json(AreaBody::new(&response.data))))
}

#[utoipa::path(
    get,
    path = "/areas",
    operation_id = "tasks_area_list",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(AreaListQuery),
    responses(
        (status = 200, description = "The company's areas not removed (the removed ones too with `include_removed=true`), by `name`, then `id`; any member reads them", body = AreaListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): TasksState,
    actor: Actor,
    ApiQuery(query): ApiQuery<AreaListQuery>,
) -> Result<Json<AreaListBody>, UseCaseError> {
    let response = usecases
        .list_areas
        .handle(
            &actor,
            ListAreasRequest {
                page: query.page,
                per_page: query.per_page,
                include_removed: query.include_removed.unwrap_or(false),
            },
        )
        .await?;
    Ok(Json(AreaListBody {
        data: response.data.iter().map(AreaData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/areas/{id}",
    operation_id = "tasks_area_get",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The area's id")),
    responses(
        (status = 200, description = "The area; any member reads it", body = AreaBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 404, description = "No such area in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<AreaBody>, UseCaseError> {
    let response = usecases
        .get_area
        .handle(&actor, GetAreaRequest { id })
        .await?;
    Ok(Json(AreaBody::new(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/areas/{id}",
    operation_id = "tasks_area_update",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The area's id")),
    request_body(
        content = UpdateAreaBody,
        description = "Only the fields that change: the name; any other field answers 400"
    ),
    responses(
        (status = 200, description = "The area with the changes", body = AreaBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sector:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such area in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another area of the company has this name (`area_name_in_use`), or it was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateAreaBody>,
) -> Result<Json<AreaBody>, UseCaseError> {
    let response = usecases
        .update_area
        .handle(
            &actor,
            UpdateAreaRequest {
                id,
                name: body.name,
            },
        )
        .await?;
    Ok(Json(AreaBody::new(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/areas/{id}",
    operation_id = "tasks_area_remove",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The area's id")),
    responses(
        (status = 200, description = "The area, removed: its tasks keep it", body = AreaBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sector:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such area in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "A sector was registered in it at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The area has sectors not removed (`area_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<AreaBody>, UseCaseError> {
    let response = usecases
        .remove_area
        .handle(&actor, RemoveAreaRequest { id })
        .await?;
    Ok(Json(AreaBody::new(&response.data)))
}
