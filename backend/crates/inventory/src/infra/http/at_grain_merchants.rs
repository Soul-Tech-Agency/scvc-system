use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::usecases::stock_balance::at_grain_merchants::{
    BalancesAtGrainMerchantsRequest, BalancesAtGrainMerchantsResponse,
    BalancesAtGrainMerchantsUseCase, GrainMerchantBalance, GrainMerchantLine, HarvestBalance,
};

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum GrainMerchantBalanceStatusData {
    Ok,
    Forbidden,
    PartnerRemoved,
    DocumentMismatch,
    NoMatchingHarvest,
}

impl From<&GrainMerchantBalance> for GrainMerchantBalanceStatusData {
    fn from(balance: &GrainMerchantBalance) -> Self {
        match balance {
            GrainMerchantBalance::Forbidden => Self::Forbidden,
            GrainMerchantBalance::PartnerRemoved => Self::PartnerRemoved,
            GrainMerchantBalance::DocumentMismatch => Self::DocumentMismatch,
            GrainMerchantBalance::NoMatchingHarvest => Self::NoMatchingHarvest,
            GrainMerchantBalance::Found(_) => Self::Ok,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainMerchantSideData {
    id: Uuid,
    #[schema(example = "Cerealista Central")]
    name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainMerchantHarvestData {
    #[schema(example = "Soja 25/26")]
    name: String,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
    #[schema(example = 900_000_000)]
    quantity: i64,
}

impl From<&HarvestBalance> for GrainMerchantHarvestData {
    fn from(found: &HarvestBalance) -> Self {
        Self {
            name: found.harvest.name().to_string(),
            starts_on: found.harvest.starts_on(),
            ends_on: found.harvest.ends_on(),
            quantity: found.quantity,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainMerchantBalanceData {
    link_id: Uuid,
    grain_merchant: GrainMerchantSideData,
    status: GrainMerchantBalanceStatusData,
    harvests: Vec<GrainMerchantHarvestData>,
    #[schema(required = true, example = 900_000_000)]
    quantity: Option<i64>,
}

impl From<&GrainMerchantLine> for GrainMerchantBalanceData {
    fn from(line: &GrainMerchantLine) -> Self {
        Self {
            link_id: line.link_id,
            grain_merchant: GrainMerchantSideData {
                id: line.grain_merchant_company_id,
                name: line.grain_merchant_name.clone(),
            },
            status: (&line.balance).into(),
            harvests: line
                .balance
                .harvests()
                .iter()
                .map(GrainMerchantHarvestData::from)
                .collect(),
            quantity: line.balance.quantity(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainMerchantBalancesData {
    lines: Vec<GrainMerchantBalanceData>,
    #[schema(example = 900_000_000)]
    quantity: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainMerchantBalancesBody {
    data: GrainMerchantBalancesData,
}

impl From<&BalancesAtGrainMerchantsResponse> for GrainMerchantBalancesBody {
    fn from(response: &BalancesAtGrainMerchantsResponse) -> Self {
        Self {
            data: GrainMerchantBalancesData {
                lines: response
                    .data
                    .iter()
                    .map(GrainMerchantBalanceData::from)
                    .collect(),
                quantity: response.quantity(),
            },
        }
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct GrainMerchantBalancesQuery {
    harvest_id: Uuid,
}

#[utoipa::path(
    get,
    path = "/stock-balances/at-grain-merchants",
    operation_id = "inventory_stock_balance_at_grain_merchants",
    tag = "inventory",
    security(("session" = [])),
    params(GrainMerchantBalancesQuery),
    responses(
        (status = 200, description = "The farm's own grain at each grain merchant linked to it, one line per link, for a harvest of the farm (the active company). `status` is the first that applies: `forbidden` (the reader lacks `stock_balance:read` there), `partner_removed`, `document_mismatch` (the linked partner no longer has the farm's document), `no_matching_harvest`, or `ok`. `harvests` has the grain merchant's harvests of the same crop whose dates overlap (and of the same season when both have one), each counted whole, only when `ok`. Quantities are in grams and may be below zero; a line's `quantity` is `null` for `forbidden`, `partner_removed`, and `document_mismatch`, and 0 for `no_matching_harvest`; the top `quantity` sums the others", body = GrainMerchantBalancesBody),
        (status = 400, description = "Malformed query, `harvest_id` missing included (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `stock_balance:read`, or not a user, such as an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such harvest in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecase): State<Arc<BalancesAtGrainMerchantsUseCase>>,
    actor: Actor,
    ApiQuery(query): ApiQuery<GrainMerchantBalancesQuery>,
) -> Result<Json<GrainMerchantBalancesBody>, UseCaseError> {
    let response = usecase
        .handle(
            &actor,
            BalancesAtGrainMerchantsRequest {
                harvest_id: query.harvest_id,
            },
        )
        .await?;
    Ok(Json(GrainMerchantBalancesBody::from(&response)))
}
