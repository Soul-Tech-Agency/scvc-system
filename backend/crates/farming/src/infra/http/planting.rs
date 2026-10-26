use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{FarmingState, present};
use crate::application::usecases::PlantingDetails;
use crate::application::usecases::planting::get::GetPlantingRequest;
use crate::application::usecases::planting::list::ListPlantingsRequest;
use crate::application::usecases::planting::purge::PurgePlantingRequest;
use crate::application::usecases::planting::register::RegisterPlantingRequest;
use crate::application::usecases::planting::remove::RemovePlantingRequest;
use crate::application::usecases::planting::update::UpdatePlantingRequest;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterPlantingBody {
    field_id: Uuid,
    harvest_id: Uuid,
    #[schema(example = 2_420_000)]
    planted_area_m2: Option<i64>,
    #[schema(example = "2025-10-15")]
    planted_on: Option<NaiveDate>,
    #[schema(example = "TMG 7063")]
    cultivar: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePlantingBody {
    #[schema(example = 2_000_000)]
    planted_area_m2: Option<i64>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<NaiveDate>, example = "2025-10-15")]
    planted_on: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, example = "TMG 7063")]
    cultivar: Option<Option<String>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PlantingData {
    id: Uuid,
    field_id: Uuid,
    #[schema(required = true, example = "Talhão A")]
    field_name: Option<String>,
    #[schema(required = true, example = "Paraúna")]
    property_name: Option<String>,
    harvest_id: Uuid,
    #[schema(required = true, example = "Milho safrinha 2026")]
    harvest_name: Option<String>,
    #[schema(required = true, example = "corn")]
    crop: Option<String>,
    #[schema(required = true, example = "second")]
    season: Option<String>,
    #[schema(required = true, example = "2026-01-01")]
    starts_on: Option<NaiveDate>,
    #[schema(required = true, example = "2026-08-31")]
    ends_on: Option<NaiveDate>,
    #[schema(example = 2_420_000)]
    planted_area_m2: i64,
    #[schema(required = true)]
    planted_on: Option<NaiveDate>,
    #[schema(required = true, example = "DKB 255")]
    cultivar: Option<String>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&PlantingDetails> for PlantingData {
    fn from(details: &PlantingDetails) -> Self {
        let planting = &details.planting;
        let harvest = details.harvest.as_ref();
        Self {
            id: planting.id(),
            field_id: planting.field_id(),
            field_name: details.field_name.clone(),
            property_name: details.property_name.clone(),
            harvest_id: planting.harvest_id(),
            harvest_name: harvest.map(|harvest| harvest.name.clone()),
            crop: harvest.map(|harvest| harvest.crop.clone()),
            season: harvest.and_then(|harvest| harvest.season.clone()),
            starts_on: harvest.map(|harvest| harvest.starts_on),
            ends_on: harvest.map(|harvest| harvest.ends_on),
            planted_area_m2: planting.planted_area_m2(),
            planted_on: planting.planted_on(),
            cultivar: planting.cultivar().map(str::to_string),
            created_at: planting.created_at(),
            deleted_at: planting.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PlantingBody {
    data: PlantingData,
}

impl PlantingBody {
    fn new(details: &PlantingDetails) -> Self {
        Self {
            data: details.into(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PlantingListBody {
    data: Vec<PlantingData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PlantingListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    field_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    property_id: Option<Uuid>,
}

#[utoipa::path(
    post,
    path = "/plantings",
    operation_id = "farming_planting_register",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterPlantingBody,
    responses(
        (status = 201, description = "The plantio: the talhão in the safra, its planted area starting as the talhão's", body = PlantingBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such talhão or safra in the company, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "The talhão already has a plantio in this safra (`planting_exists`), or it changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The talhão was removed (`field_removed`), or invalid data (`invalid`, with `field`: a planted area above the talhão's)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): FarmingState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterPlantingBody>,
) -> Result<(StatusCode, Json<PlantingBody>), UseCaseError> {
    let response = usecases
        .register_planting
        .handle(
            &actor,
            RegisterPlantingRequest {
                field_id: body.field_id,
                harvest_id: body.harvest_id,
                planted_area_m2: body.planted_area_m2,
                planted_on: body.planted_on,
                cultivar: body.cultivar,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, Json(PlantingBody::new(&response.data))))
}

#[utoipa::path(
    get,
    path = "/plantings",
    operation_id = "farming_planting_list",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(PlantingListQuery),
    responses(
        (status = 200, description = "The company's plantios not removed, by the safra's `starts_on` (newest first), then the talhão's name", body = PlantingListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is not a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): FarmingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PlantingListQuery>,
) -> Result<Json<PlantingListBody>, UseCaseError> {
    let response = usecases
        .list_plantings
        .handle(
            &actor,
            ListPlantingsRequest {
                page: query.page,
                per_page: query.per_page,
                field_id: query.field_id,
                harvest_id: query.harvest_id,
                property_id: query.property_id,
            },
        )
        .await?;
    Ok(Json(PlantingListBody {
        data: response.data.iter().map(PlantingData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/plantings/{id}",
    operation_id = "farming_planting_get",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The plantio's id")),
    responses(
        (status = 200, description = "The plantio; a safra inventory no longer finds has its fields `null`", body = PlantingBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such plantio in the company, it was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PlantingBody>, UseCaseError> {
    let response = usecases
        .get_planting
        .handle(&actor, GetPlantingRequest { id })
        .await?;
    Ok(Json(PlantingBody::new(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/plantings/{id}",
    operation_id = "farming_planting_update",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The plantio's id")),
    request_body(
        content = UpdatePlantingBody,
        description = "Only the fields that change: the planted area, the planting date, and the cultivar (`null` clears them); the talhão and the safra cannot change, and any other field answers 400"
    ),
    responses(
        (status = 200, description = "The plantio with the changes", body = PlantingBody),
        (status = 400, description = "Malformed request or an unknown field such as `field_id` or `harvest_id` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such plantio in the company, it was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`: a planted area above the talhão's)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdatePlantingBody>,
) -> Result<Json<PlantingBody>, UseCaseError> {
    let response = usecases
        .update_planting
        .handle(
            &actor,
            UpdatePlantingRequest {
                id,
                planted_area_m2: body.planted_area_m2,
                planted_on: body.planted_on,
                cultivar: body.cultivar,
            },
        )
        .await?;
    Ok(Json(PlantingBody::new(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/plantings/{id}",
    operation_id = "farming_planting_remove",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The plantio's id")),
    responses(
        (status = 200, description = "The plantio, removed", body = PlantingBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such plantio in the company, it was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The plantio has applications, colheitas, or expenses (`planting_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PlantingBody>, UseCaseError> {
    let response = usecases
        .remove_planting
        .handle(&actor, RemovePlantingRequest { id })
        .await?;
    Ok(Json(PlantingBody::new(&response.data)))
}

#[utoipa::path(
    post,
    path = "/plantings/{id}/purge",
    operation_id = "farming_planting_purge",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The plantio's id")),
    responses(
        (status = 200, description = "The plantio as it was before it was erased for good", body = PlantingBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the owner purges (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such plantio in the company, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The plantio has applications, colheitas, or expenses (`planting_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PlantingBody>, UseCaseError> {
    let response = usecases
        .purge_planting
        .handle(&actor, PurgePlantingRequest { id })
        .await?;
    Ok(Json(PlantingBody::new(&response.data)))
}
