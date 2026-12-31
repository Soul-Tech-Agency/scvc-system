use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::InventoryState;
use crate::application::usecases::harvest::costs::HarvestCostsRequest;
use crate::application::usecases::harvest::get::GetHarvestRequest;
use crate::application::usecases::harvest::list::ListHarvestsRequest;
use crate::application::usecases::harvest::purge::PurgeHarvestRequest;
use crate::application::usecases::harvest::register::RegisterHarvestRequest;
use crate::application::usecases::harvest::remove::RemoveHarvestRequest;
use crate::application::usecases::harvest::update::UpdateHarvestRequest;
use crate::enterprise::entities::harvest::Harvest;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterHarvestBody {
    #[schema(example = "Soja 2025/26")]
    name: String,
    #[schema(example = "soybean")]
    crop: String,
    #[schema(example = "second")]
    season: Option<String>,
    #[schema(example = "2025-09-01")]
    starts_on: NaiveDate,
    #[schema(example = "2026-04-30")]
    ends_on: NaiveDate,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateHarvestBody {
    name: Option<String>,
    starts_on: Option<NaiveDate>,
    ends_on: Option<NaiveDate>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, example = "second")]
    season: Option<Option<String>>,
}

pub(super) fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestData {
    id: Uuid,
    name: String,
    #[schema(example = "soybean")]
    crop: String,
    #[schema(required = true, example = "second")]
    season: Option<String>,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Harvest> for HarvestData {
    fn from(harvest: &Harvest) -> Self {
        Self {
            id: harvest.id(),
            name: harvest.name().to_string(),
            crop: harvest.crop().as_str().to_string(),
            season: harvest.season().map(|season| season.as_str().to_string()),
            starts_on: harvest.starts_on(),
            ends_on: harvest.ends_on(),
            created_at: harvest.created_at(),
            deleted_at: harvest.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestBody {
    data: HarvestData,
}

impl From<&Harvest> for HarvestBody {
    fn from(harvest: &Harvest) -> Self {
        Self {
            data: HarvestData::from(harvest),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestListBody {
    data: Vec<HarvestData>,
    meta: PageMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestCostItemData {
    product_id: Uuid,
    #[schema(required = true, example = "Diesel S10")]
    product_name: Option<String>,
    #[schema(required = true, example = "fuel")]
    category: Option<String>,
    #[schema(required = true, example = "diesel_s10")]
    subcategory: Option<String>,
    #[schema(required = true, example = "liter")]
    unit: Option<String>,
    #[schema(example = 1_200_000)]
    quantity: i64,
    #[schema(example = 732_000)]
    cost: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestCostsData {
    harvest_id: Uuid,
    items: Vec<HarvestCostItemData>,
    #[schema(example = 1_832_000)]
    total: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestCostsBody {
    data: HarvestCostsData,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HarvestListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "soybean")]
    crop: Option<String>,
    #[param(example = "2026-02-15")]
    date: Option<NaiveDate>,
}

#[utoipa::path(
    post,
    path = "/harvests",
    operation_id = "inventory_harvest_register",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterHarvestBody,
    responses(
        (status = 201, description = "The harvest", body = HarvestBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `harvest:create` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "Another harvest of the company has this name (`harvest_name_in_use`), or one was registered at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The period crosses another harvest of the same crop and type (`harvest_overlap`, naming it), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): InventoryState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterHarvestBody>,
) -> Result<(StatusCode, Json<HarvestBody>), UseCaseError> {
    let response = usecases
        .register_harvest
        .handle(
            &actor,
            RegisterHarvestRequest {
                name: body.name,
                crop: body.crop,
                season: body.season,
                starts_on: body.starts_on,
                ends_on: body.ends_on,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, Json(HarvestBody::from(&response.data))))
}

#[utoipa::path(
    get,
    path = "/harvests",
    operation_id = "inventory_harvest_list",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(HarvestListQuery),
    responses(
        (status = 200, description = "The company's harvests not removed, latest start first (`starts_on`, then `id`); `date` keeps the harvests whose period contains it", body = HarvestListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `harvest:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or crop (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): InventoryState,
    actor: Actor,
    ApiQuery(query): ApiQuery<HarvestListQuery>,
) -> Result<Json<HarvestListBody>, UseCaseError> {
    let response = usecases
        .list_harvests
        .handle(
            &actor,
            ListHarvestsRequest {
                page: query.page,
                per_page: query.per_page,
                crop: query.crop,
                date: query.date,
            },
        )
        .await?;
    Ok(Json(HarvestListBody {
        data: response.data.iter().map(HarvestData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/harvests/{id}",
    operation_id = "inventory_harvest_get",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The harvest's id")),
    responses(
        (status = 200, description = "The harvest", body = HarvestBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `harvest:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such harvest in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<HarvestBody>, UseCaseError> {
    let response = usecases
        .get_harvest
        .handle(&actor, GetHarvestRequest { id })
        .await?;
    Ok(Json(HarvestBody::from(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/harvests/{id}",
    operation_id = "inventory_harvest_update",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The harvest's id")),
    request_body(
        content = UpdateHarvestBody,
        description = "Only the fields that change: the name, the dates, and the type (`season`: `first`, `second`, `third`, or `null` to clear it); the crop cannot change, and any other field answers 400. Changing the dates does not move stock already in the harvest"
    ),
    responses(
        (status = 200, description = "The harvest with the changes", body = HarvestBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `harvest:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such harvest in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another harvest of the company has this name (`harvest_name_in_use`), or it was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The new period or type crosses another harvest of the same crop and type (`harvest_overlap`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateHarvestBody>,
) -> Result<Json<HarvestBody>, UseCaseError> {
    let response = usecases
        .update_harvest
        .handle(
            &actor,
            UpdateHarvestRequest {
                id,
                name: body.name,
                starts_on: body.starts_on,
                ends_on: body.ends_on,
                season: body.season,
            },
        )
        .await?;
    Ok(Json(HarvestBody::from(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/harvests/{id}",
    operation_id = "inventory_harvest_remove",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The harvest's id")),
    responses(
        (status = 200, description = "The harvest, removed", body = HarvestBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `harvest:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such harvest in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The harvest was changed at the same time, or a movement just put stock in it (`conflict`)", body = ErrorBody),
        (status = 422, description = "A balance of the harvest is not zero (`harvest_has_stock`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<HarvestBody>, UseCaseError> {
    let response = usecases
        .remove_harvest
        .handle(&actor, RemoveHarvestRequest { id })
        .await?;
    Ok(Json(HarvestBody::from(&response.data)))
}

#[utoipa::path(
    post,
    path = "/harvests/{id}/purge",
    operation_id = "inventory_harvest_purge",
    tag = "inventory",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The harvest's id")),
    responses(
        (status = 200, description = "The harvest as it was before being deleted for good, removed or not", body = HarvestBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner purges (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such harvest in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The harvest was used or changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A movement used the harvest, in a line or as `used_in_harvest_id` (`harvest_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<HarvestBody>, UseCaseError> {
    let response = usecases
        .purge_harvest
        .handle(&actor, PurgeHarvestRequest { id })
        .await?;
    Ok(Json(HarvestBody::from(&response.data)))
}

#[utoipa::path(
    get,
    path = "/harvests/{id}/costs",
    operation_id = "inventory_harvest_costs",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The harvest's id")),
    responses(
        (status = 200, description = "For each product outside grain, the quantity (in its smallest unit) and the cost (in cents) used in the harvest: the exits and losses with this `used_in_harvest_id`, minus their reversals, ordered by product name; and their total", body = HarvestCostsBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `harvest:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such harvest in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn costs(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<HarvestCostsBody>, UseCaseError> {
    let response = usecases
        .harvest_costs
        .handle(&actor, HarvestCostsRequest { id })
        .await?;
    let labels = &response.labels;
    Ok(Json(HarvestCostsBody {
        data: HarvestCostsData {
            harvest_id: response.data.harvest.id(),
            items: response
                .data
                .items
                .iter()
                .map(|item| {
                    let product = labels.product(item.product_id);
                    HarvestCostItemData {
                        product_id: item.product_id,
                        product_name: product.map(|product| product.name().to_string()),
                        category: product.map(|product| product.category().category().to_string()),
                        subcategory: product
                            .and_then(|product| product.category().subcategory())
                            .map(str::to_string),
                        unit: product.map(|product| product.unit().as_str().to_string()),
                        quantity: item.quantity,
                        cost: item.cost,
                    }
                })
                .collect(),
            total: response.data.total,
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_update_body_refuses_the_crop() {
        assert!(
            serde_json::from_value::<UpdateHarvestBody>(serde_json::json!({ "crop": "corn" }))
                .is_err()
        );
        let body: UpdateHarvestBody =
            serde_json::from_value(serde_json::json!({ "ends_on": "2026-05-31" })).unwrap();
        assert_eq!(body.ends_on, Some("2026-05-31".parse().unwrap()));
        assert!(body.name.is_none());
    }
}
