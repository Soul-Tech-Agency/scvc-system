use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, DomainError, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{FarmingState, present};
use crate::application::usecases::FieldDetails;
use crate::application::usecases::field::get::GetFieldRequest;
use crate::application::usecases::field::list::ListFieldsRequest;
use crate::application::usecases::field::purge::PurgeFieldRequest;
use crate::application::usecases::field::register::RegisterFieldRequest;
use crate::application::usecases::field::remove::RemoveFieldRequest;
use crate::application::usecases::field::update::UpdateFieldRequest;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterFieldBody {
    property_id: Option<Uuid>,
    #[serde(default)]
    #[schema(example = "Talhão A")]
    name: String,
    #[schema(value_type = i64, required = false, example = 2_420_000)]
    area_m2: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateFieldBody {
    #[schema(example = "Talhão A")]
    name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    property_id: Option<Option<Uuid>>,
    #[schema(example = 2_420_000)]
    area_m2: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FieldData {
    id: Uuid,
    #[schema(required = true)]
    property_id: Option<Uuid>,
    #[schema(required = true, example = "Paraúna")]
    property_name: Option<String>,
    #[schema(example = "Talhão A")]
    name: String,
    #[schema(example = 2_420_000)]
    area_m2: i64,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&FieldDetails> for FieldData {
    fn from(details: &FieldDetails) -> Self {
        let field = &details.field;
        Self {
            id: field.id(),
            property_id: field.property_id(),
            property_name: details.property_name.clone(),
            name: field.name().to_string(),
            area_m2: field.area_m2(),
            created_at: field.created_at(),
            deleted_at: field.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FieldBody {
    data: FieldData,
}

impl FieldBody {
    fn new(details: &FieldDetails) -> Self {
        Self {
            data: details.into(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FieldListBody {
    data: Vec<FieldData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FieldListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    property_id: Option<Uuid>,
    without_property: Option<bool>,
    #[param(example = "Talhão")]
    search: Option<String>,
}

#[utoipa::path(
    post,
    path = "/fields",
    operation_id = "farming_field_register",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterFieldBody,
    responses(
        (status = 201, description = "The talhão, its area in square meters", body = FieldBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such propriedade in the company, it was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another talhão of the same propriedade (or without one) has this name (`field_name_in_use`), or it changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`: an area of zero or below, a bad name)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): FarmingState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterFieldBody>,
) -> Result<(StatusCode, Json<FieldBody>), UseCaseError> {
    let response = usecases
        .register_field
        .handle(
            &actor,
            RegisterFieldRequest {
                property_id: body.property_id,
                name: body.name,
                area_m2: body.area_m2.ok_or_else(|| DomainError::Invalid {
                    field: "area_m2",
                    message: "Informe a área do talhão.".to_string(),
                })?,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, Json(FieldBody::new(&response.data))))
}

#[utoipa::path(
    get,
    path = "/fields",
    operation_id = "farming_field_list",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(FieldListQuery),
    responses(
        (status = 200, description = "The company's talhões not removed, by the propriedade's name (none first), then `name`, then `id`", body = FieldListBody),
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
    ApiQuery(query): ApiQuery<FieldListQuery>,
) -> Result<Json<FieldListBody>, UseCaseError> {
    let response = usecases
        .list_fields
        .handle(
            &actor,
            ListFieldsRequest {
                page: query.page,
                per_page: query.per_page,
                property_id: query.property_id,
                without_property: query.without_property.unwrap_or(false),
                search: query.search,
            },
        )
        .await?;
    Ok(Json(FieldListBody {
        data: response.data.iter().map(FieldData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/fields/{id}",
    operation_id = "farming_field_get",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The talhão's id")),
    responses(
        (status = 200, description = "The talhão", body = FieldBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such talhão in the company, it was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<FieldBody>, UseCaseError> {
    let response = usecases
        .get_field
        .handle(&actor, GetFieldRequest { id })
        .await?;
    Ok(Json(FieldBody::new(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/fields/{id}",
    operation_id = "farming_field_update",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The talhão's id")),
    request_body(
        content = UpdateFieldBody,
        description = "Only the fields that change: the name, the propriedade (`null` for none), and the area; any other field answers 400. The plantios keep their planted area"
    ),
    responses(
        (status = 200, description = "The talhão with the changes", body = FieldBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such talhão or propriedade in the company, one was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another talhão of the same propriedade (or without one) has this name (`field_name_in_use`), or it changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateFieldBody>,
) -> Result<Json<FieldBody>, UseCaseError> {
    let response = usecases
        .update_field
        .handle(
            &actor,
            UpdateFieldRequest {
                id,
                name: body.name,
                property_id: body.property_id,
                area_m2: body.area_m2,
            },
        )
        .await?;
    Ok(Json(FieldBody::new(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/fields/{id}",
    operation_id = "farming_field_remove",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The talhão's id")),
    responses(
        (status = 200, description = "The talhão, removed: its plantios stay as history and take no new application or colheita", body = FieldBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such talhão in the company, it was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<FieldBody>, UseCaseError> {
    let response = usecases
        .remove_field
        .handle(&actor, RemoveFieldRequest { id })
        .await?;
    Ok(Json(FieldBody::new(&response.data)))
}

#[utoipa::path(
    post,
    path = "/fields/{id}/purge",
    operation_id = "farming_field_purge",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The talhão's id")),
    responses(
        (status = 200, description = "The talhão as it was before it was erased for good", body = FieldBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the owner purges (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such talhão in the company, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "A plantio was added to it at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The talhão has plantios (`field_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<FieldBody>, UseCaseError> {
    let response = usecases
        .purge_field
        .handle(&actor, PurgeFieldRequest { id })
        .await?;
    Ok(Json(FieldBody::new(&response.data)))
}
