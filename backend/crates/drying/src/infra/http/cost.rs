use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::DryingState;
use crate::application::usecases::cost_item::get::DryingCostItemsResponse;
use crate::application::usecases::cost_item::update::UpdateDryingCostItemsRequest;
use crate::application::usecases::report::cost::{
    DryingCostReportRequest, DryingCostReportResponse,
};

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CostItemInput {
    category_id: Uuid,
    #[schema(value_type = i32, minimum = 1, maximum = 100, example = 80)]
    share: serde_json::Number,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateCostItemsBody {
    items: Vec<CostItemInput>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CostItemData {
    category_id: Uuid,
    #[schema(required = true, example = "Energia")]
    category_name: Option<String>,
    #[schema(example = 80)]
    share: i16,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CostItemsData {
    items: Vec<CostItemData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CostItemsBody {
    data: CostItemsData,
}

impl CostItemsBody {
    fn new(response: DryingCostItemsResponse) -> Self {
        Self {
            data: CostItemsData {
                items: response
                    .data
                    .items()
                    .iter()
                    .map(|item| CostItemData {
                        category_id: item.category_id,
                        category_name: response.category_names.get(&item.category_id).cloned(),
                        share: item.share,
                    })
                    .collect(),
            },
        }
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CostReportQuery {
    #[param(example = "2026-02-01")]
    from: NaiveDate,
    #[param(example = "2026-04-30")]
    to: NaiveDate,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReportItemData {
    category_id: Uuid,
    #[schema(required = true, example = "Energia")]
    category_name: Option<String>,
    #[schema(example = 3_000_000)]
    total: i64,
    #[schema(example = 80)]
    share: i16,
    #[schema(example = 2_400_000)]
    counted: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReportProductData {
    product_id: Uuid,
    #[schema(example = "Soja")]
    product_name: String,
    received_kg: i64,
    dried_kg: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CostReportData {
    from: NaiveDate,
    to: NaiveDate,
    items: Vec<ReportItemData>,
    #[schema(example = 10_000_000)]
    cost: i64,
    #[schema(example = 12_000_000)]
    received_kg: i64,
    #[schema(example = 7_500_000)]
    dried_kg: i64,
    #[schema(example = 20_000_000)]
    received_sacks: i64,
    #[schema(example = 12_500_000)]
    dried_sacks: i64,
    #[schema(required = true, example = 50)]
    cost_per_received_sack: Option<i64>,
    #[schema(required = true, example = 80)]
    cost_per_dried_sack: Option<i64>,
    #[schema(required = true, example = 120)]
    fee_per_sack: Option<i64>,
    #[schema(required = true, example = 70)]
    difference_per_sack: Option<i64>,
    products: Vec<ReportProductData>,
    /// Only `true`, and only for the assistant: no figure holds the payroll
    #[serde(skip_serializing_if = "Option::is_none")]
    payroll_left_out: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CostReportBody {
    data: CostReportData,
}

impl CostReportBody {
    fn new(response: DryingCostReportResponse) -> Self {
        let cost = response.data;
        Self {
            data: CostReportData {
                from: response.from,
                to: response.to,
                items: cost
                    .lines
                    .into_iter()
                    .map(|line| ReportItemData {
                        category_id: line.category_id,
                        category_name: response.category_names.get(&line.category_id).cloned(),
                        total: line.total,
                        share: line.share,
                        counted: line.counted,
                    })
                    .collect(),
                cost: cost.cost,
                received_kg: cost.received_kg,
                dried_kg: cost.dried_kg,
                received_sacks: cost.received_sacks,
                dried_sacks: cost.dried_sacks,
                cost_per_received_sack: cost.cost_per_received_sack,
                cost_per_dried_sack: cost.cost_per_dried_sack,
                fee_per_sack: cost.fee_per_sack,
                difference_per_sack: cost.difference_per_sack,
                products: response
                    .products
                    .into_iter()
                    .map(|product| ReportProductData {
                        product_id: product.grain.product_id,
                        product_name: product.product_name,
                        received_kg: product.grain.received_kg,
                        dried_kg: product.grain.dried_kg,
                    })
                    .collect(),
                payroll_left_out: response.payroll_left_out.then_some(true),
            },
        }
    }
}

#[utoipa::path(
    get,
    path = "/drying/cost-items",
    operation_id = "drying_cost_items_get",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "The expense categories that count in the drying cost, in order, each with its percentage; a category `finance` no longer finds has `category_name` null", body = CostItemsBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `drying_cost:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get_items(
    State(usecases): DryingState,
    actor: Actor,
) -> Result<Json<CostItemsBody>, UseCaseError> {
    let response = usecases.get_cost_items.handle(&actor).await?;
    Ok(Json(CostItemsBody::new(response)))
}

#[utoipa::path(
    put,
    path = "/drying/cost-items",
    operation_id = "drying_cost_items_update",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = UpdateCostItemsBody,
        description = "The whole list, in order, at most 50 items; `[]` clears it. A category new to the list must be an expense category of the company in `finance`"
    ),
    responses(
        (status = 200, description = "The list as saved", body = CostItemsBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `drying_cost:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such category in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 422, description = "A percentage outside 1 to 100, an income category, a category twice, or more than 50 items (`invalid`, with `field` as `items.<index>.share` or `items.<index>.category_id`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update_items(
    State(usecases): DryingState,
    actor: Actor,
    ApiJson(body): ApiJson<UpdateCostItemsBody>,
) -> Result<Json<CostItemsBody>, UseCaseError> {
    let response = usecases
        .update_cost_items
        .handle(
            &actor,
            UpdateDryingCostItemsRequest {
                items: body
                    .items
                    .into_iter()
                    .map(|item| {
                        (
                            item.category_id,
                            item.share
                                .as_i64()
                                .and_then(|share| i32::try_from(share).ok())
                                .unwrap_or(0),
                        )
                    })
                    .collect(),
            },
        )
        .await?;
    Ok(Json(CostItemsBody::new(response)))
}

#[utoipa::path(
    get,
    path = "/drying/reports/cost",
    operation_id = "drying_cost_report",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(CostReportQuery),
    responses(
        (status = 200, description = "The drying and cleaning cost of the period, computed on each read: money in cents, weights in kg, sacas in hundredths; the figures per saca are null without grain, and the fee and the difference null while the fee is not set. For the assistant, a period that isn't whole months already ended has no payroll (then `payroll_left_out` is `true`): neither its categories nor an employee's pay in another one, in no figure", body = CostReportBody),
        (status = 400, description = "A missing or malformed date (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `drying_cost:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 422, description = "`from` after `to` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn report(
    State(usecases): DryingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<CostReportQuery>,
) -> Result<Json<CostReportBody>, UseCaseError> {
    let response = usecases
        .cost_report
        .handle(
            &actor,
            DryingCostReportRequest {
                from: query.from,
                to: query.to,
            },
        )
        .await?;
    Ok(Json(CostReportBody::new(response)))
}
