use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::FarmingState;
use crate::application::usecases::property::get::GetPropertyRequest;
use crate::application::usecases::property::list::ListPropertiesRequest;
use crate::application::usecases::property::purge::PurgePropertyRequest;
use crate::application::usecases::property::register::RegisterPropertyRequest;
use crate::application::usecases::property::remove::RemovePropertyRequest;
use crate::application::usecases::property::update::UpdatePropertyRequest;
use crate::enterprise::entities::property::Property;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterPropertyBody {
    #[serde(default)]
    #[schema(example = "Paraúna")]
    name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePropertyBody {
    #[schema(example = "Paraúna")]
    name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PropertyData {
    id: Uuid,
    #[schema(example = "Paraúna")]
    name: String,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Property> for PropertyData {
    fn from(property: &Property) -> Self {
        Self {
            id: property.id(),
            name: property.name().to_string(),
            created_at: property.created_at(),
            deleted_at: property.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PropertyBody {
    data: PropertyData,
}

impl PropertyBody {
    fn new(property: &Property) -> Self {
        Self {
            data: property.into(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PropertyListBody {
    data: Vec<PropertyData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PropertyListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "Para")]
    search: Option<String>,
}

#[utoipa::path(
    post,
    path = "/properties",
    operation_id = "farming_property_register",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterPropertyBody,
    responses(
        (status = 201, description = "The propriedade", body = PropertyBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another propriedade of the company has this name (`property_name_in_use`), or one was registered at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): FarmingState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterPropertyBody>,
) -> Result<(StatusCode, Json<PropertyBody>), UseCaseError> {
    let response = usecases
        .register_property
        .handle(&actor, RegisterPropertyRequest { name: body.name })
        .await?;
    Ok((StatusCode::CREATED, Json(PropertyBody::new(&response.data))))
}

#[utoipa::path(
    get,
    path = "/properties",
    operation_id = "farming_property_list",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(PropertyListQuery),
    responses(
        (status = 200, description = "The company's propriedades not removed, by `name`, then `id`", body = PropertyListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is not a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page or search (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): FarmingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PropertyListQuery>,
) -> Result<Json<PropertyListBody>, UseCaseError> {
    let response = usecases
        .list_properties
        .handle(
            &actor,
            ListPropertiesRequest {
                page: query.page,
                per_page: query.per_page,
                search: query.search,
            },
        )
        .await?;
    Ok(Json(PropertyListBody {
        data: response.data.iter().map(PropertyData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/properties/{id}",
    operation_id = "farming_property_get",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The propriedade's id")),
    responses(
        (status = 200, description = "The propriedade", body = PropertyBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such propriedade in the company, it was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PropertyBody>, UseCaseError> {
    let response = usecases
        .get_property
        .handle(&actor, GetPropertyRequest { id })
        .await?;
    Ok(Json(PropertyBody::new(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/properties/{id}",
    operation_id = "farming_property_update",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The propriedade's id")),
    request_body(
        content = UpdatePropertyBody,
        description = "Only the fields that change: the name; any other field answers 400"
    ),
    responses(
        (status = 200, description = "The propriedade with the changes", body = PropertyBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such propriedade in the company, it was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another propriedade of the company has this name (`property_name_in_use`), or it was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdatePropertyBody>,
) -> Result<Json<PropertyBody>, UseCaseError> {
    let response = usecases
        .update_property
        .handle(
            &actor,
            UpdatePropertyRequest {
                id,
                name: body.name,
            },
        )
        .await?;
    Ok(Json(PropertyBody::new(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/properties/{id}",
    operation_id = "farming_property_remove",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The propriedade's id")),
    responses(
        (status = 200, description = "The propriedade, removed: its talhões keep it, with its name", body = PropertyBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such propriedade in the company, it was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PropertyBody>, UseCaseError> {
    let response = usecases
        .remove_property
        .handle(&actor, RemovePropertyRequest { id })
        .await?;
    Ok(Json(PropertyBody::new(&response.data)))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/purge",
    operation_id = "farming_property_purge",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The propriedade's id")),
    responses(
        (status = 200, description = "The propriedade as it was before it was erased for good", body = PropertyBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the owner purges (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such propriedade in the company, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "A talhão was put in it at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A talhão uses or used it (`property_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PropertyBody>, UseCaseError> {
    let response = usecases
        .purge_property
        .handle(&actor, PurgePropertyRequest { id })
        .await?;
    Ok(Json(PropertyBody::new(&response.data)))
}
