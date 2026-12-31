use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::InventoryState;
use super::harvest::present;
use crate::application::usecases::product::get::GetProductRequest;
use crate::application::usecases::product::list::ListProductsRequest;
use crate::application::usecases::product::purge::PurgeProductRequest;
use crate::application::usecases::product::register::RegisterProductRequest;
use crate::application::usecases::product::remove::RemoveProductRequest;
use crate::application::usecases::product::update::UpdateProductRequest;
use crate::enterprise::entities::product::Product;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterProductBody {
    #[schema(example = "Diesel S10")]
    name: String,
    #[schema(example = "fuel")]
    category: String,
    #[serde(default)]
    #[schema(example = "diesel_s10")]
    subcategory: Option<String>,
    #[schema(example = "liter")]
    unit: String,
    /// Seeds in kg: grams per package
    #[schema(example = 20000)]
    package_grams: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateProductBody {
    #[schema(example = "Diesel S10 comum")]
    name: Option<String>,
    /// Seeds in kg: grams per package
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i64>, example = 20000)]
    package_grams: Option<Option<i64>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductData {
    id: Uuid,
    name: String,
    #[schema(example = "fuel")]
    category: String,
    #[schema(required = true, example = "diesel_s10")]
    subcategory: Option<String>,
    #[schema(example = "liter")]
    unit: String,
    #[schema(required = true, example = 20000)]
    package_grams: Option<i64>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Product> for ProductData {
    fn from(product: &Product) -> Self {
        Self {
            id: product.id(),
            name: product.name().to_string(),
            category: product.category().category().to_string(),
            subcategory: product.category().subcategory().map(str::to_string),
            unit: product.unit().as_str().to_string(),
            package_grams: product.package_grams(),
            created_at: product.created_at(),
            deleted_at: product.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductBody {
    data: ProductData,
}

impl From<&Product> for ProductBody {
    fn from(product: &Product) -> Self {
        Self {
            data: ProductData::from(product),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductListBody {
    data: Vec<ProductData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ProductListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "fuel")]
    category: Option<String>,
    #[param(example = "diesel_s10")]
    subcategory: Option<String>,
    #[param(example = "diesel")]
    search: Option<String>,
}

#[utoipa::path(
    post,
    path = "/products",
    operation_id = "inventory_product_register",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = RegisterProductBody,
        description = "`category`, `subcategory` (absent only for `other`), and `unit` (`kilogram`, `liter`, or `unit`) as stored; see the product categories of the inventory module"
    ),
    responses(
        (status = 201, description = "The product", body = ProductBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `product:create` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "Another product of the company has this name (`product_name_in_use`), or one was registered at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data, such as a sub-item of another category or a unit the category does not allow (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): InventoryState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterProductBody>,
) -> Result<(StatusCode, Json<ProductBody>), UseCaseError> {
    let response = usecases
        .register_product
        .handle(
            &actor,
            RegisterProductRequest {
                name: body.name,
                category: body.category,
                subcategory: body.subcategory,
                unit: body.unit,
                package_grams: body.package_grams,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, Json(ProductBody::from(&response.data))))
}

#[utoipa::path(
    get,
    path = "/products",
    operation_id = "inventory_product_list",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(ProductListQuery),
    responses(
        (status = 200, description = "The company's products not removed, newest first; `search` matches the name without accents or case", body = ProductListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `product:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, category, or sub-item (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): InventoryState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ProductListQuery>,
) -> Result<Json<ProductListBody>, UseCaseError> {
    let response = usecases
        .list_products
        .handle(
            &actor,
            ListProductsRequest {
                page: query.page,
                per_page: query.per_page,
                category: query.category,
                subcategory: query.subcategory,
                search: query.search,
            },
        )
        .await?;
    Ok(Json(ProductListBody {
        data: response.data.iter().map(ProductData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/products/{id}",
    operation_id = "inventory_product_get",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The product's id")),
    responses(
        (status = 200, description = "The product", body = ProductBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `product:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such product in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ProductBody>, UseCaseError> {
    let response = usecases
        .get_product
        .handle(&actor, GetProductRequest { id })
        .await?;
    Ok(Json(ProductBody::from(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/products/{id}",
    operation_id = "inventory_product_update",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The product's id")),
    request_body(
        content = UpdateProductBody,
        description = "Only the name and a seed's `package_grams` (`null` clears it) can change; the category, the sub-item, and the unit cannot, and any other field answers 400"
    ),
    responses(
        (status = 200, description = "The product with the change", body = ProductBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `product:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such product in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another product of the company has this name (`product_name_in_use`), or it was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid name, or a `package_grams` that isn't of a seed in kilograms or isn't above zero (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateProductBody>,
) -> Result<Json<ProductBody>, UseCaseError> {
    let response = usecases
        .update_product
        .handle(
            &actor,
            UpdateProductRequest {
                id,
                name: body.name,
                package_grams: body.package_grams,
            },
        )
        .await?;
    Ok(Json(ProductBody::from(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/products/{id}",
    operation_id = "inventory_product_remove",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The product's id")),
    responses(
        (status = 200, description = "The product, removed", body = ProductBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `product:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such product in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The product was changed at the same time, or a movement just put stock in it (`conflict`)", body = ErrorBody),
        (status = 422, description = "A balance of the product is not zero (`product_has_stock`), or it is a grain's residue product (`product_is_residue_product`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ProductBody>, UseCaseError> {
    let response = usecases
        .remove_product
        .handle(&actor, RemoveProductRequest { id })
        .await?;
    Ok(Json(ProductBody::from(&response.data)))
}

#[utoipa::path(
    post,
    path = "/products/{id}/purge",
    operation_id = "inventory_product_purge",
    tag = "inventory",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The product's id")),
    responses(
        (status = 200, description = "The product as it was before being deleted for good, removed or not", body = ProductBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner purges (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such product in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The product was used or changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The product is in a movement line (`product_in_use`), or is or was a grain's residue product (`product_is_residue_product`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ProductBody>, UseCaseError> {
    let response = usecases
        .purge_product
        .handle(&actor, PurgeProductRequest { id })
        .await?;
    Ok(Json(ProductBody::from(&response.data)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_update_body_refuses_the_category_and_the_unit() {
        assert!(
            serde_json::from_value::<UpdateProductBody>(serde_json::json!({ "unit": "liter" }))
                .is_err()
        );
        assert!(
            serde_json::from_value::<UpdateProductBody>(serde_json::json!({ "category": "fuel" }))
                .is_err()
        );
        assert!(
            serde_json::from_value::<UpdateProductBody>(serde_json::json!({ "name": "Diesel" }))
                .is_ok()
        );
    }
}
