use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{ContractSummaryData, FinanceState, TitleSummaryData};
use super::title::{InstallmentBody, inputs};
use crate::application::usecases::Labels;
use crate::application::usecases::purchase::get::{GetPurchaseRequest, GetPurchaseUseCase};
use crate::application::usecases::purchase::list::{ListPurchasesRequest, ListPurchasesUseCase};
use crate::application::usecases::purchase::register::{
    RegisterPurchaseRequest, RegisterPurchaseUseCase,
};
use crate::application::usecases::purchase::update::{
    UpdatePurchaseRequest, UpdatePurchaseUseCase,
};
use crate::application::usecases::purchase::{ContractInput, SpotPriceInput};
use crate::enterprise::entities::purchase::Purchase;

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
pub struct SpotPriceBody {
    board_price_id: Option<Uuid>,
    #[schema(example = 200)]
    premium: Option<i64>,
}

impl SpotPriceBody {
    fn input(self) -> SpotPriceInput {
        SpotPriceInput {
            board_price_id: self.board_price_id,
            premium: self.premium,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
pub struct ContractPriceBody {
    contract_id: Uuid,
    board_price_id: Option<Uuid>,
}

impl ContractPriceBody {
    fn input(self) -> ContractInput {
        ContractInput {
            contract_id: self.contract_id,
            board_price_id: self.board_price_id,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterPurchaseBody {
    producer_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    #[schema(example = 21_600_000)]
    quantity: i64,
    #[schema(example = "2026-03-10")]
    purchased_on: NaiveDate,
    spot_price: Option<SpotPriceBody>,
    contract: Option<ContractPriceBody>,
    installments: Option<Vec<InstallmentBody>>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePurchaseBody {
    spot_price: Option<SpotPriceBody>,
    contract: Option<ContractPriceBody>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SpotPriceData {
    board_price_id: Uuid,
    #[schema(example = 5_900)]
    board_price: i64,
    #[schema(required = true)]
    board_price_effective_at: Option<DateTime<Utc>>,
    #[schema(example = 200)]
    premium: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseItemData {
    quantity: i64,
    #[schema(required = true)]
    price_per_sack: Option<i64>,
    #[schema(required = true)]
    board_price_id: Option<Uuid>,
    #[schema(required = true)]
    board_price: Option<i64>,
    #[schema(required = true)]
    board_price_effective_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    value: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseData {
    id: Uuid,
    producer_id: Uuid,
    #[schema(required = true, example = "João da Silva")]
    producer_name: Option<String>,
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    quantity: i64,
    purchased_on: NaiveDate,
    #[schema(example = "priced")]
    status: String,
    #[schema(required = true)]
    stock_movement_id: Option<Uuid>,
    #[schema(required = true, example = "insufficient_stock")]
    rejection_code: Option<String>,
    #[schema(required = true)]
    spot_price: Option<SpotPriceData>,
    #[serde(flatten)]
    contract: ContractSummaryData,
    items: Vec<PurchaseItemData>,
    #[schema(required = true)]
    value: Option<i64>,
    #[serde(flatten)]
    title: TitleSummaryData,
    created_at: DateTime<Utc>,
}

impl PurchaseData {
    fn new(purchase: &Purchase, labels: &Labels) -> Self {
        let item = purchase.item();
        let entry = item.board_price_id().and_then(|id| labels.board_price(id));
        Self {
            id: purchase.id(),
            producer_id: purchase.producer_id(),
            producer_name: labels.partner(purchase.producer_id()).map(str::to_string),
            product_id: purchase.product_id(),
            product_name: labels
                .product(purchase.product_id())
                .map(|product| product.name.clone()),
            harvest_id: purchase.harvest_id(),
            harvest_name: purchase
                .harvest_id()
                .and_then(|id| labels.harvest(id))
                .map(str::to_string),
            quantity: purchase.quantity(),
            purchased_on: purchase.purchased_on(),
            status: purchase.status().as_str().to_string(),
            stock_movement_id: purchase.stock_movement_id(),
            rejection_code: purchase.rejection_code().map(str::to_string),
            spot_price: purchase.spot_price().map(|spot| SpotPriceData {
                board_price_id: spot.board_price_id(),
                board_price: spot.board_price(),
                board_price_effective_at: labels
                    .board_price(spot.board_price_id())
                    .map(|entry| entry.effective_at()),
                premium: spot.premium(),
            }),
            contract: ContractSummaryData::of(purchase.contract_id(), labels),
            items: vec![PurchaseItemData {
                quantity: item.quantity(),
                price_per_sack: item.price_per_sack(),
                board_price_id: item.board_price_id(),
                board_price: entry.map(|entry| entry.price_per_sack()),
                board_price_effective_at: entry.map(|entry| entry.effective_at()),
                value: item.value(),
            }],
            value: purchase.value(),
            title: TitleSummaryData::from_labels(labels, purchase.id()),
            created_at: purchase.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseBody {
    data: PurchaseData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseListBody {
    data: Vec<PurchaseData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PurchaseListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    producer_id: Option<Uuid>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(example = "pending")]
    status: Option<String>,
    #[param(example = "2026-03-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    to: Option<NaiveDate>,
    contract_id: Option<Uuid>,
}

#[utoipa::path(
    post,
    path = "/purchases",
    operation_id = "finance_purchase_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = RegisterPurchaseBody,
        description = "A purchase of a producer's grain he has in the warehouse, priced by `spot_price` (the lousa entry in effect at the end of `purchased_on`, or another entry in effect at some moment of that date, plus the typed premium), by `contract` (an open purchase contract of the producer for the product and the purchase's harvest: its price, or the lousa plus the contract's premium for one a fixar), or neither, to be priced later. `installments` only with a price, adding up to its value"
    ),
    responses(
        (status = 201, description = "The purchase; once priced, its payable is generated. `inventory` then moves the grain (`stock_movement_id` is set) or refuses it (the purchase is canceled, with `rejection_code`)", body = PurchaseBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The producer, the product, the harvest, the contract, or the lousa entry doesn't exist in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The contract changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The producer doesn't have the quantity of that harvest (`insufficient_stock`), a product outside `Grain` (`product_not_grain`), a harvest of another crop (`harvest_crop_mismatch`), no lousa in effect (`board_price_missing`), an entry not in effect that day (`board_price_not_in_effect`), a contract of another partner, product, or kind (`contract_mismatch`), of another harvest (`contract_harvest_mismatch`), or closed (`contract_closed`), installments that don't add up (`installments_total_mismatch`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterPurchaseBody>,
) -> Result<(StatusCode, Json<PurchaseBody>), UseCaseError> {
    let response =
        RegisterPurchaseUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                RegisterPurchaseRequest {
                    producer_id: body.producer_id,
                    product_id: body.product_id,
                    harvest_id: body.harvest_id,
                    quantity: body.quantity,
                    purchased_on: body.purchased_on,
                    spot_price: body.spot_price.map(SpotPriceBody::input),
                    contract: body.contract.map(ContractPriceBody::input),
                    installments: body.installments.map(inputs),
                },
            )
            .await?;
    Ok((
        StatusCode::CREATED,
        Json(PurchaseBody {
            data: PurchaseData::new(&response.data, &response.labels),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/purchases",
    operation_id = "finance_purchase_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(PurchaseListQuery),
    responses(
        (status = 200, description = "The company's purchases, latest first (`purchased_on`, `created_at`, then `id`); `status` is `pending`, `priced`, `canceled`, or `reverted`; `from` and `to` are dates on `purchased_on`", body = PurchaseListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, status, or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PurchaseListQuery>,
) -> Result<Json<PurchaseListBody>, UseCaseError> {
    let response = ListPurchasesUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListPurchasesRequest {
                page: query.page,
                per_page: query.per_page,
                producer_id: query.producer_id,
                product_id: query.product_id,
                harvest_id: query.harvest_id,
                status: query.status,
                from: query.from,
                to: query.to,
                contract_id: query.contract_id,
            },
        )
        .await?;
    Ok(Json(PurchaseListBody {
        data: response
            .data
            .iter()
            .map(|purchase| PurchaseData::new(purchase, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/purchases/{id}",
    operation_id = "finance_purchase_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The purchase's id")),
    responses(
        (status = 200, description = "The purchase, with its price, its payable, and the stock's answer", body = PurchaseBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such purchase in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PurchaseBody>, UseCaseError> {
    let response = GetPurchaseUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetPurchaseRequest { id })
        .await?;
    Ok(Json(PurchaseBody {
        data: PurchaseData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    patch,
    path = "/purchases/{id}",
    operation_id = "finance_purchase_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The purchase's id")),
    request_body(
        content = UpdatePurchaseBody,
        description = "Prices a pending purchase: `spot_price` or `contract`, chosen as in `finance_purchase_register`; any other field answers 400"
    ),
    responses(
        (status = 200, description = "The purchase; once priced, its payable is generated", body = PurchaseBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such purchase, contract, or lousa entry in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It, or the contract, changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Not pending (`purchase_not_pending`), or the price rules of `finance_purchase_register`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdatePurchaseBody>,
) -> Result<Json<PurchaseBody>, UseCaseError> {
    let response = UpdatePurchaseUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            UpdatePurchaseRequest {
                id,
                spot_price: body.spot_price.map(SpotPriceBody::input),
                contract: body.contract.map(ContractPriceBody::input),
            },
        )
        .await?;
    Ok(Json(PurchaseBody {
        data: PurchaseData::new(&response.data, &response.labels),
    }))
}
