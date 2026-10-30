use axum::Json;
use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{WeighingState, present};
use crate::application::usecases::AliasLabels;
use crate::application::usecases::product_alias::get::GetProductAliasRequest;
use crate::application::usecases::product_alias::list::ListProductAliasesRequest;
use crate::application::usecases::product_alias::update::UpdateProductAliasRequest;
use crate::enterprise::entities::product_alias::ProductAlias;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateProductAliasBody {
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    product_id: Option<Option<Uuid>>,
    no_stock: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductAliasData {
    id: Uuid,
    scale_id: Uuid,
    #[schema(required = true, example = "Balança da matriz")]
    scale_name: Option<String>,
    #[schema(example = "3")]
    external_id: String,
    #[schema(required = true, example = "MILHO EM GRAO")]
    name: Option<String>,
    #[schema(required = true)]
    product_id: Option<Uuid>,
    #[schema(required = true, example = "Milho")]
    product_name: Option<String>,
    #[schema(required = true, example = "grain")]
    product_category: Option<String>,
    #[schema(required = true, example = "corn")]
    product_subcategory: Option<String>,
    #[schema(required = true, example = "kilogram")]
    product_unit: Option<String>,
    no_stock: bool,
    created_at: DateTime<Utc>,
}

impl ProductAliasData {
    fn new(alias: &ProductAlias, labels: &AliasLabels) -> Self {
        let linked = alias.product_id().and_then(|id| labels.product(id));
        Self {
            id: alias.id(),
            scale_id: alias.scale_id(),
            scale_name: labels.scale_name(alias.scale_id()).map(str::to_string),
            external_id: alias.external_id().to_string(),
            name: alias.name().map(str::to_string),
            product_id: alias.product_id(),
            product_name: alias
                .product_id()
                .and_then(|id| labels.link_name(id))
                .map(str::to_string),
            product_category: linked.map(|linked| linked.category.clone()),
            product_subcategory: linked.and_then(|linked| linked.subcategory.clone()),
            product_unit: linked.map(|linked| linked.unit.clone()),
            no_stock: alias.no_stock(),
            created_at: alias.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductAliasBody {
    data: ProductAliasData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductAliasListBody {
    data: Vec<ProductAliasData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ProductAliasListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    scale_id: Option<Uuid>,
    linked: Option<bool>,
    product_id: Option<Uuid>,
    no_stock: Option<bool>,
    #[param(example = "milho")]
    search: Option<String>,
}

#[utoipa::path(
    get,
    path = "/product-aliases",
    operation_id = "weighing_product_alias_list",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(ProductAliasListQuery),
    responses(
        (status = 200, description = "The company's product codes, newest first (`created_at`, then `id`), with the linked product's name, category, subcategory, and unit (`null` when it no longer exists); `search` matches part of the name or of the scale code (`external_id`), without accents, capitals, or punctuation", body = ProductAliasListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `product_alias:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or search (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): WeighingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ProductAliasListQuery>,
) -> Result<Json<ProductAliasListBody>, UseCaseError> {
    let response = usecases
        .list_product_aliases
        .handle(
            &actor,
            ListProductAliasesRequest {
                page: query.page,
                per_page: query.per_page,
                scale_id: query.scale_id,
                linked: query.linked,
                product_id: query.product_id,
                no_stock: query.no_stock,
                search: query.search,
            },
        )
        .await?;
    Ok(Json(ProductAliasListBody {
        data: response
            .data
            .iter()
            .map(|alias| ProductAliasData::new(alias, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/product-aliases/{id}",
    operation_id = "weighing_product_alias_get",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The product alias's id")),
    responses(
        (status = 200, description = "The product code", body = ProductAliasBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `product_alias:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such code in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ProductAliasBody>, UseCaseError> {
    let response = usecases
        .get_product_alias
        .handle(&actor, GetProductAliasRequest { id })
        .await?;
    Ok(Json(ProductAliasBody {
        data: ProductAliasData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    patch,
    path = "/product-aliases/{id}",
    operation_id = "weighing_product_alias_update",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The product alias's id")),
    request_body(
        content = UpdateProductAliasBody,
        description = "`{ product_id }` links the code to a product of the company measured in kilograms; `{ product_id: null }` unlinks it; `{ no_stock: true }` marks a code whose tickets never go to the stock (e.g. firewood) and moves its tickets waiting for links to Skipped, `{ no_stock: false }` unmarks it and leaves Skipped tickets as they are. `product_id` and `no_stock` never come together; a marked code can't be linked, nor a linked code marked. Nothing else changes"
    ),
    responses(
        (status = 200, description = "The code with its new link", body = ProductAliasBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `product_alias:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such code or product in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The code was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The product is not measured in kilograms (`product_not_in_kilograms`), a marked code linked to a product or a linked code marked (`no_stock_with_product`), or `product_id` and `no_stock` together (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateProductAliasBody>,
) -> Result<Json<ProductAliasBody>, UseCaseError> {
    let response = usecases
        .update_product_alias
        .handle(
            &actor,
            UpdateProductAliasRequest {
                id,
                product_id: body.product_id,
                no_stock: body.no_stock,
            },
        )
        .await?;
    Ok(Json(ProductAliasBody {
        data: ProductAliasData::new(&response.data, &response.labels),
    }))
}
