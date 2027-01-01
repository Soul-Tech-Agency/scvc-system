use axum::Json;
use axum::extract::State;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::usecases::Labels;
use crate::application::usecases::quality_standard::QualityItemInput;
use crate::application::usecases::quality_standard::get::{
    GetQualityStandardRequest, GetQualityStandardUseCase,
};
use crate::application::usecases::quality_standard::list::{
    ListQualityStandardsRequest, ListQualityStandardsUseCase,
};
use crate::application::usecases::quality_standard::update::{
    UpdateQualityStandardRequest, UpdateQualityStandardUseCase,
};
use crate::enterprise::entities::quality_standard::{QualityItems, QualityStandard};

pub const ITEMS_RULES: &str = "Each item is `{ name, limit }`, the whole list in order (at most 50; names unique without case): `limit` is `{ \"kind\": \"maximum\", \"value\", \"unit\" }` (the most allowed: `value` a decimal, as a number or a string, from 0 with up to 2 places, at most 100 for `percent`; `unit` `percent`, `celsius`, or `units`), `{ \"kind\": \"yes_no\", \"allowed\" }` (e.g., `Insetos vivos`: `false`), or `{ \"kind\": \"text\", \"text\" }` (e.g., `Tipo de produto`: `Declarado Intacta`), without the fields of the other kinds; names (up to 200 characters) and texts (up to 10,000) are trimmed, without control characters";

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct QualityLimitBody {
    #[schema(example = "maximum")]
    kind: String,
    #[schema(value_type = Option<String>, example = "14.00")]
    value: Option<Decimal>,
    #[schema(example = "percent")]
    unit: Option<String>,
    allowed: Option<bool>,
    text: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct QualityItemBody {
    #[schema(example = "Umidade")]
    name: String,
    limit: QualityLimitBody,
}

pub fn item_inputs(items: Vec<QualityItemBody>) -> Vec<QualityItemInput> {
    items
        .into_iter()
        .map(|item| QualityItemInput {
            name: item.name,
            kind: item.limit.kind,
            value: item.limit.value,
            unit: item.limit.unit,
            allowed: item.limit.allowed,
            text: item.limit.text,
        })
        .collect()
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QualityLimitData {
    #[schema(example = "maximum")]
    kind: String,
    #[schema(required = true, example = "14")]
    value: Option<String>,
    #[schema(required = true, example = "percent")]
    unit: Option<String>,
    #[schema(required = true)]
    allowed: Option<bool>,
    #[schema(required = true)]
    text: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QualityItemData {
    #[schema(example = 1)]
    position: i16,
    #[schema(example = "Umidade")]
    name: String,
    limit: QualityLimitData,
}

impl QualityItemData {
    pub fn list(items: &QualityItems) -> Vec<Self> {
        items
            .items()
            .iter()
            .map(|item| {
                let limit = item.limit();
                Self {
                    position: item.position(),
                    name: item.name().to_string(),
                    limit: QualityLimitData {
                        kind: limit.kind().as_str().to_string(),
                        value: limit.max_value().map(|value| value.to_string()),
                        unit: limit.unit().map(|unit| unit.as_str().to_string()),
                        allowed: limit.allowed(),
                        text: limit.text().map(str::to_string),
                    },
                }
            })
            .collect()
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QualityStandardData {
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    items: Vec<QualityItemData>,
}

impl QualityStandardData {
    fn new(standard: &QualityStandard, labels: &Labels) -> Self {
        Self {
            product_id: standard.product_id(),
            product_name: labels
                .product(standard.product_id())
                .map(|product| product.name.clone()),
            items: QualityItemData::list(standard.items()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QualityStandardBody {
    data: QualityStandardData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QualityStandardListBody {
    data: Vec<QualityStandardData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct QualityStandardListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    product_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateQualityStandardBody {
    items: Vec<QualityItemBody>,
}

#[utoipa::path(
    get,
    path = "/quality-standards",
    operation_id = "finance_quality_standard_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(QualityStandardListQuery),
    responses(
        (status = 200, description = "The company's classification standards, one per product, by the product's name (a product the catalog no longer finds last, with `product_name` `null`); each with its items in order", body = QualityStandardListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `quality_standard:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<QualityStandardListQuery>,
) -> Result<Json<QualityStandardListBody>, UseCaseError> {
    let response =
        ListQualityStandardsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListQualityStandardsRequest {
                    page: query.page,
                    per_page: query.per_page,
                    product_id: query.product_id,
                },
            )
            .await?;
    Ok(Json(QualityStandardListBody {
        data: response
            .data
            .iter()
            .map(|standard| QualityStandardData::new(standard, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/quality-standards/{product_id}",
    operation_id = "finance_quality_standard_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("product_id" = Uuid, Path, description = "The product's id (a `Grain` product of the company)")),
    responses(
        (status = 200, description = "The product's classification standard, with its items in order", body = QualityStandardBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `quality_standard:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The product has no standard in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(product_id): ApiPath<Uuid>,
) -> Result<Json<QualityStandardBody>, UseCaseError> {
    let response =
        GetQualityStandardUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, GetQualityStandardRequest { product_id })
            .await?;
    Ok(Json(QualityStandardBody {
        data: QualityStandardData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    patch,
    path = "/quality-standards/{product_id}",
    operation_id = "finance_quality_standard_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("product_id" = Uuid, Path, description = "The product's id (a `Grain` product of the company)")),
    request_body(content = UpdateQualityStandardBody, description = ITEMS_RULES),
    responses(
        (status = 200, description = "The product's standard as saved: `items` replace the old ones, and an empty list removes it (`items` empty). Sale contracts never copy it: each one has only the items typed for it", body = QualityStandardBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `quality_standard:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such product in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A product outside `Grain` (`product_not_grain`), or invalid items (`invalid`, with `field` `items`): a name empty, repeated without case (\"Este item já está no padrão.\"), past 200 characters, or with a control character; a text past 10,000 characters; a maximum below 0, above 100 for `percent`, or with more than 2 places; a text item without text; more than 50 items", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(product_id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateQualityStandardBody>,
) -> Result<Json<QualityStandardBody>, UseCaseError> {
    let response =
        UpdateQualityStandardUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                UpdateQualityStandardRequest {
                    product_id,
                    items: item_inputs(body.items),
                },
            )
            .await?;
    Ok(Json(QualityStandardBody {
        data: QualityStandardData::new(&response.data, &response.labels),
    }))
}
