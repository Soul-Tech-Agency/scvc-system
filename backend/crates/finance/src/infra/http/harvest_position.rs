use axum::Json;
use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiQuery, ErrorBody};
use shared_kernel::{Actor, DomainError, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, ValueLeftData};
use crate::application::usecases::harvest_position::{
    HarvestPositionRequest, HarvestPositionUseCase, OwnerBalance, ProductPosition,
};
use crate::enterprise::entities::partner_contract::LABEL;

#[derive(Debug, Serialize, ToSchema)]
pub struct OwnerBalanceData {
    #[schema(required = true)]
    owner_id: Option<Uuid>,
    #[schema(required = true, example = "Magno Antonio Moreira Lemos")]
    owner_name: Option<String>,
    #[schema(example = 1_105_800_000)]
    quantity: i64,
    #[schema(example = "house")]
    group: String,
}

impl From<OwnerBalance> for OwnerBalanceData {
    fn from(owner: OwnerBalance) -> Self {
        Self {
            owner_id: owner.owner_id,
            owner_name: owner.owner_name,
            quantity: owner.quantity,
            group: owner.group.as_str().to_string(),
        }
    }
}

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
    to_deliver_by_value: ValueLeftData,
    to_receive_by_value: ValueLeftData,
    company_stock: i64,
    #[schema(example = 30_000_000)]
    uncovered: i64,
    #[schema(required = true)]
    owners: Option<Vec<OwnerBalanceData>>,
    #[schema(required = true)]
    house_total: Option<i64>,
    #[schema(required = true)]
    third_party_total: Option<i64>,
    #[schema(required = true, example = -3_600_000)]
    owing_total: Option<i64>,
    #[schema(required = true)]
    silo_total: Option<i64>,
}

impl TryFrom<ProductPosition> for ProductPositionData {
    type Error = DomainError;

    fn try_from(line: ProductPosition) -> Result<Self, DomainError> {
        let position = line.position;
        let balances = line.balances;
        Ok(Self {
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
            to_deliver_by_value: position.to_deliver_by_value.into(),
            to_receive_by_value: position.to_receive_by_value.into(),
            company_stock: position.company_stock,
            uncovered: position.uncovered()?,
            house_total: balances.as_ref().map(|balances| balances.house_total),
            third_party_total: balances.as_ref().map(|balances| balances.third_party_total),
            owing_total: balances.as_ref().map(|balances| balances.owing_total),
            silo_total: balances.as_ref().map(|balances| balances.silo_total),
            owners: balances.map(|balances| balances.owners.into_iter().map(Into::into).collect()),
        })
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestPositionTotals {
    bought: i64,
    sold: i64,
    #[schema(required = true)]
    owing_total: Option<i64>,
    #[schema(required = true)]
    silo_total: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestPositionClosingData {
    id: Uuid,
    closed_at: DateTime<Utc>,
    partial: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerContractPositionLine {
    id: Uuid,
    #[schema(example = "Contrato de sócio")]
    label: &'static str,
    #[schema(example = "004/2026")]
    number: String,
    #[schema(example = "open")]
    status: &'static str,
    seller_id: Uuid,
    #[schema(required = true)]
    seller_name: Option<String>,
    buyer_id: Uuid,
    #[schema(required = true)]
    buyer_name: Option<String>,
    quantity: i64,
    delivered: i64,
    to_deliver: i64,
    price_per_sack: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerContractPositionTotals {
    quantity: i64,
    delivered: i64,
    /// Open contracts only
    to_deliver: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerContractPositionProduct {
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    contracts: Vec<PartnerContractPositionLine>,
    totals: PartnerContractPositionTotals,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestPositionData {
    harvest_id: Uuid,
    #[schema(example = "Soja 2025/26")]
    harvest_name: String,
    #[schema(required = true)]
    closing: Option<HarvestPositionClosingData>,
    products: Vec<ProductPositionData>,
    totals: HarvestPositionTotals,
    /// The harvest's partner contracts (contratos de sócio), apart from every figure above;
    /// `null` for a caller without `partner_contract:read` (the owner has it) and for an
    /// assistant connection
    #[schema(required = true)]
    partner_contracts: Option<Vec<PartnerContractPositionProduct>>,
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
        (status = 200, description = "The harvest's trading position, computed now: one block per grain product with a purchase, a sale, an open contract, or a balance of the harvest, ordered by name. Purchases and sales not canceled or reverted count; `bought_unpriced` and `sold_unpriced` are the quantities without a price; the averages are per saca of the priced items, gross (before withheld taxes, without freight, drying, or commissions), `null` without priced items; `gain_per_sack` and `gross_result` (the smaller priced quantity times the gain, from the exact averages) are `null` when either average is; `to_deliver` and `to_receive` are the open contracts' remainders, without the contracts by value, whose remainder is in `to_deliver_by_value` and `to_receive_by_value`: how many open ones still lack something (`contracts`) and how much, in cents (`value`); `uncovered` = `to_deliver − (company_stock + to_receive)`: positive is short, negative is grain without destination. Quantities in grams, prices and money in cents. `owners` lists every balance of the product in the harvest other than 0 (a producer's balance may be negative: grain that left beyond what he had, until a transfer covers it), `owner_id` `null` for the company, `group` `house` (the company and the sócios of the settings) or `third_party`, the house first (the company first), then by `owner_name`; `house_total` and `third_party_total` sum only the positive balances of their group, `owing_total` sums the negative ones (zero or less), and `silo_total` is net: `house_total + third_party_total + owing_total`; `owners`, the totals, and `owing_total` (also in `totals` with `silo_total`) come only for the owner or a member who also has `stock_balance:read`, `null` otherwise. `closing` is the harvest's closing in force (`id`, `closed_at`, `partial`), `null` when there is none or it was reopened: the figures here stay live", body = HarvestPositionBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `finance_report:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such harvest in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "No `harvest_id`, or quantities too large to sum (`invalid`, with `field`)", body = ErrorBody),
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
            closing: response.closing.map(|closing| HarvestPositionClosingData {
                id: closing.id(),
                closed_at: closing.closed_at(),
                partial: closing.partial(),
            }),
            products: response
                .products
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, _>>()?,
            partner_contracts: response.partner_contracts.map(|products| {
                products
                    .into_iter()
                    .map(|product| PartnerContractPositionProduct {
                        product_id: product.product_id,
                        product_name: product.product_name,
                        totals: PartnerContractPositionTotals {
                            quantity: product.quantity,
                            delivered: product.delivered,
                            to_deliver: product.to_deliver,
                        },
                        contracts: product
                            .contracts
                            .into_iter()
                            .map(|line| PartnerContractPositionLine {
                                id: line.id,
                                label: LABEL,
                                number: line.number,
                                status: if line.open { "open" } else { "closed" },
                                seller_id: line.seller_id,
                                seller_name: line.seller_name,
                                buyer_id: line.buyer_id,
                                buyer_name: line.buyer_name,
                                quantity: line.quantity,
                                delivered: line.delivered,
                                to_deliver: line.to_deliver,
                                price_per_sack: line.price_per_sack,
                            })
                            .collect(),
                    })
                    .collect()
            }),
            totals: HarvestPositionTotals {
                bought: response.bought,
                sold: response.sold,
                owing_total: response.owing_total,
                silo_total: response.silo_total,
            },
        },
    }))
}
