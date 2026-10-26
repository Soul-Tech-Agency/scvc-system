use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::usecases::harvest_position::{
    HarvestPositionRequest, HarvestPositionUseCase, ProductPosition,
};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HarvestPositionQuery {
    #[param(value_type = Uuid)]
    harvest_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductPositionData {
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(example = 240_000_000)]
    bought: i64,
    bought_unpriced: i64,
    #[schema(required = true, example = 11_550)]
    average_purchase_price: Option<i64>,
    #[schema(example = 180_000_000)]
    sold: i64,
    sold_unpriced: i64,
    #[schema(required = true, example = 12_000)]
    average_sale_price: Option<i64>,
    #[schema(required = true, example = 450)]
    gain_per_sack: Option<i64>,
    #[schema(required = true, example = 1_350_000)]
    gross_result: Option<i64>,
    to_deliver: i64,
    to_receive: i64,
    company_stock: i64,
    #[schema(example = 30_000_000)]
    uncovered: i64,
    #[schema(required = true, value_type = Option<Vec<Object>>)]
    owners: Option<Vec<serde_json::Value>>,
    #[schema(required = true)]
    house_total: Option<i64>,
    #[schema(required = true)]
    third_party_total: Option<i64>,
    #[schema(required = true)]
    silo_total: Option<i64>,
}

impl From<ProductPosition> for ProductPositionData {
    fn from(line: ProductPosition) -> Self {
        let position = line.position;
        Self {
            product_id: line.product_id,
            product_name: line.product_name,
            bought: position.bought.quantity(),
            bought_unpriced: position.bought.unpriced(),
            average_purchase_price: position.bought.average_price(),
            sold: position.sold.quantity(),
            sold_unpriced: position.sold.unpriced(),
            average_sale_price: position.sold.average_price(),
            gain_per_sack: position.gain_per_sack(),
            gross_result: position.gross_result(),
            to_deliver: position.to_deliver,
            to_receive: position.to_receive,
            company_stock: position.company_stock,
            uncovered: position.uncovered(),
            owners: None,
            house_total: None,
            third_party_total: None,
            silo_total: None,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestPositionTotals {
    bought: i64,
    sold: i64,
    #[schema(required = true)]
    silo_total: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestPositionData {
    harvest_id: Uuid,
    #[schema(example = "Soja 2025/26")]
    harvest_name: String,
    #[schema(required = true, value_type = Option<Object>)]
    closing: Option<serde_json::Value>,
    products: Vec<ProductPositionData>,
    totals: HarvestPositionTotals,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestPositionBody {
    data: HarvestPositionData,
}

#[utoipa::path(
    get,
    path = "/finance/reports/harvest-position",
    operation_id = "finance_harvest_position",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(HarvestPositionQuery),
    responses(
        (status = 200, description = "The harvest's trading position, computed now: one block per grain product with a purchase, a sale, or an open contract of the harvest, ordered by name. Purchases and sales not canceled or reverted count; `bought_unpriced` and `sold_unpriced` are the quantities without a price; the averages are per saca of the priced items, gross (before withheld taxes, without freight, drying, or commissions), `null` without priced items; `gain_per_sack` and `gross_result` (the smaller priced quantity times the gain, from the exact averages) are `null` when either average is; `to_deliver` and `to_receive` are the open contracts' remainders; `uncovered` = `to_deliver − (company_stock + to_receive)`: positive is short, negative is grain without destination. Quantities in grams, prices and money in cents. `owners`, the three owner totals, and `closing` are always `null` for now (slice 2 and the closing)", body = HarvestPositionBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `finance_report:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such harvest in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "No `harvest_id` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn position(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<HarvestPositionQuery>,
) -> Result<Json<HarvestPositionBody>, UseCaseError> {
    let response = HarvestPositionUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            HarvestPositionRequest {
                harvest_id: query.harvest_id,
            },
        )
        .await?;
    Ok(Json(HarvestPositionBody {
        data: HarvestPositionData {
            harvest_id: response.harvest_id,
            harvest_name: response.harvest_name,
            closing: None,
            products: response.products.into_iter().map(Into::into).collect(),
            totals: HarvestPositionTotals {
                bought: response.bought,
                sold: response.sold,
                silo_total: None,
            },
        },
    }))
}
