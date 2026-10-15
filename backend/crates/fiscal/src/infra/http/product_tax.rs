use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::FiscalState;
use crate::application::ports::product_catalog::ProductInfo;
use crate::application::usecases::product_tax::get::GetProductTaxRequest;
use crate::application::usecases::product_tax::list::ListProductTaxesRequest;
use crate::application::usecases::product_tax::update::UpdateProductTaxRequest;
use crate::enterprise::entities::product_tax::ProductTax;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateProductTaxBody {
    #[schema(example = "10059010")]
    ncm: Option<String>,
    #[schema(example = "KG")]
    unit: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductTaxData {
    product_id: Uuid,
    #[schema(required = true, example = "Milho")]
    product_name: Option<String>,
    #[schema(required = true, example = "grain")]
    category: Option<String>,
    #[schema(required = true, example = "corn")]
    subcategory: Option<String>,
    #[schema(example = "10059010")]
    ncm: String,
    #[schema(example = "KG")]
    unit: String,
}

impl ProductTaxData {
    fn new(tax: &ProductTax, product: Option<&ProductInfo>) -> Self {
        Self {
            product_id: tax.product_id(),
            product_name: product.map(|product| product.name.clone()),
            category: product.map(|product| product.category.clone()),
            subcategory: product.and_then(|product| product.subcategory.clone()),
            ncm: tax.ncm().as_str().to_string(),
            unit: tax.unit().as_str().to_string(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductTaxBody {
    data: ProductTaxData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductTaxListBody {
    data: Vec<ProductTaxData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ProductTaxListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/product-taxes",
    operation_id = "fiscal_product_tax_list",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(ProductTaxListQuery),
    responses(
        (status = 200, description = "The fiscal data the company set for its products, ordered by product id, each with the product's name, category, and sub-item from inventory (`null` once inventory no longer finds the product). Products without fiscal data are not listed", body = ProductTaxListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `product_tax:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 502, description = "inventory could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): FiscalState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ProductTaxListQuery>,
) -> Result<Json<ProductTaxListBody>, UseCaseError> {
    let response = usecases
        .list_product_taxes
        .handle(
            &actor,
            ListProductTaxesRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    let products: &HashMap<Uuid, ProductInfo> = &response.products;
    Ok(Json(ProductTaxListBody {
        data: response
            .data
            .iter()
            .map(|tax| ProductTaxData::new(tax, products.get(&tax.product_id())))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/product-taxes/{product_id}",
    operation_id = "fiscal_product_tax_get",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("product_id" = Uuid, Path, description = "The inventory product's id")),
    responses(
        (status = 200, description = "The product's fiscal data", body = ProductTaxBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `product_tax:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The product has no fiscal data in the company (`not_found`)", body = ErrorBody),
        (status = 502, description = "inventory could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(product_id): ApiPath<Uuid>,
) -> Result<Json<ProductTaxBody>, UseCaseError> {
    let response = usecases
        .get_product_tax
        .handle(&actor, GetProductTaxRequest { product_id })
        .await?;
    Ok(Json(ProductTaxBody {
        data: ProductTaxData::new(&response.data, response.product.as_ref()),
    }))
}

#[utoipa::path(
    patch,
    path = "/product-taxes/{product_id}",
    operation_id = "fiscal_product_tax_update",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("product_id" = Uuid, Path, description = "The inventory product's id")),
    request_body(
        content = UpdateProductTaxBody,
        description = "Creates or changes the product's fiscal data: `ncm` (8 digits, required the first time) and `unit` (the commercial unit on the note, 1 to 6 characters, `KG` by default); any other field answers 400"
    ),
    responses(
        (status = 200, description = "The product's fiscal data", body = ProductTaxBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `product_tax:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such product in the company's inventory (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid NCM or unit (`invalid`, with `field`)", body = ErrorBody),
        (status = 502, description = "inventory could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(product_id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateProductTaxBody>,
) -> Result<Json<ProductTaxBody>, UseCaseError> {
    let response = usecases
        .update_product_tax
        .handle(
            &actor,
            UpdateProductTaxRequest {
                product_id,
                ncm: body.ncm,
                unit: body.unit,
            },
        )
        .await?;
    Ok(Json(ProductTaxBody {
        data: ProductTaxData::new(&response.data, response.product.as_ref()),
    }))
}
