use axum::Json;
use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{ContractSummaryData, DeliveryCommissionData, FinanceState, TitleSummaryData};
use crate::application::usecases::Labels;
use crate::application::usecases::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};
use crate::application::usecases::sale::get::{GetSaleRequest, GetSaleUseCase};
use crate::application::usecases::sale::list::{ListSalesRequest, ListSalesUseCase};
use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
use crate::enterprise::entities::sale::{Sale, SaleItem};

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateSaleBody {
    buyer_id: Option<Uuid>,
    #[schema(example = 6_500)]
    price_per_sack: Option<i64>,
    contract_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SaleItemData {
    quantity: i64,
    #[schema(required = true)]
    price_per_sack: Option<i64>,
    #[schema(required = true)]
    value: Option<i64>,
    #[schema(required = true)]
    fixation_id: Option<Uuid>,
    #[schema(required = true)]
    fixation_fixed_on: Option<NaiveDate>,
    #[schema(required = true)]
    fixation_receivable_id: Option<Uuid>,
    #[schema(required = true)]
    fixation_receivable_amount: Option<i64>,
    #[schema(required = true, example = "open")]
    fixation_receivable_status: Option<String>,
    #[schema(required = true)]
    board_price_id: Option<Uuid>,
    #[schema(required = true)]
    board_price: Option<i64>,
    #[schema(required = true)]
    board_price_effective_at: Option<DateTime<Utc>>,
}

impl SaleItemData {
    fn new(item: &SaleItem, labels: &Labels) -> Self {
        let fixation = item.fixation_id().and_then(|id| labels.fixation(id));
        let receivable = item.fixation_id().and_then(|id| labels.title_of(id));
        let entry = item.board_price_id().and_then(|id| labels.board_price(id));
        Self {
            quantity: item.quantity(),
            price_per_sack: item.price_per_sack(),
            value: item.value(),
            fixation_id: item.fixation_id(),
            fixation_fixed_on: fixation.map(|fixation| fixation.fixed_on()),
            fixation_receivable_id: receivable.map(|title| title.id()),
            fixation_receivable_amount: receivable.map(|title| title.amount()),
            fixation_receivable_status: receivable.map(|title| title.status().as_str().to_string()),
            board_price_id: item.board_price_id(),
            board_price: entry.map(|entry| entry.price_per_sack()),
            board_price_effective_at: entry.map(|entry| entry.effective_at()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SaleData {
    id: Uuid,
    movement_id: Uuid,
    #[schema(example = "exit")]
    movement_kind: String,
    #[schema(required = true)]
    ticket_id: Option<Uuid>,
    #[schema(required = true, example = "000123")]
    ticket_scale_code: Option<String>,
    #[schema(required = true)]
    buyer_id: Option<Uuid>,
    #[schema(required = true, example = "Cerealista Boa Safra")]
    buyer_name: Option<String>,
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    quantity: i64,
    sold_on: NaiveDate,
    #[schema(example = "pending")]
    status: String,
    #[schema(required = true)]
    price_per_sack: Option<i64>,
    #[serde(flatten)]
    contract: ContractSummaryData,
    items: Vec<SaleItemData>,
    unpriced_quantity: i64,
    #[schema(required = true)]
    value: Option<i64>,
    #[serde(flatten)]
    title: TitleSummaryData,
    #[schema(required = true)]
    commission: Option<DeliveryCommissionData>,
    created_at: DateTime<Utc>,
}

impl SaleData {
    fn new(sale: &Sale, labels: &Labels) -> Self {
        Self {
            id: sale.id(),
            movement_id: sale.movement_id(),
            movement_kind: sale.movement_kind().as_str().to_string(),
            ticket_id: sale.ticket_id(),
            ticket_scale_code: sale
                .ticket_id()
                .and_then(|id| labels.ticket(id))
                .map(str::to_string),
            buyer_id: sale.buyer_id(),
            buyer_name: sale
                .buyer_id()
                .and_then(|id| labels.partner(id))
                .map(str::to_string),
            product_id: sale.product_id(),
            product_name: labels
                .product(sale.product_id())
                .map(|product| product.name.clone()),
            harvest_id: sale.harvest_id(),
            harvest_name: sale
                .harvest_id()
                .and_then(|id| labels.harvest(id))
                .map(str::to_string),
            quantity: sale.quantity(),
            sold_on: sale.sold_on(),
            status: sale.status().as_str().to_string(),
            price_per_sack: sale.price_per_sack(),
            contract: ContractSummaryData::of(sale.contract_id(), labels),
            items: sale
                .items()
                .iter()
                .map(|item| SaleItemData::new(item, labels))
                .collect(),
            unpriced_quantity: sale.unpriced_quantity(),
            value: sale.value(),
            title: TitleSummaryData::from_labels(labels, sale.id()),
            commission: DeliveryCommissionData::of(labels, sale.id()),
            created_at: sale.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SaleBody {
    data: SaleData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SaleListBody {
    data: Vec<SaleData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SaleListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    buyer_id: Option<Uuid>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(example = "pending")]
    status: Option<String>,
    #[param(example = "2026-03-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    to: Option<NaiveDate>,
    contract_id: Option<Uuid>,
    ticket_id: Option<Uuid>,
    movement_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    path = "/sales",
    operation_id = "finance_sale_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(SaleListQuery),
    responses(
        (status = 200, description = "The company's sales (they follow the stock's exits from the company's own stock and its sale transfers), latest first (`sold_on`, `created_at`, then `id`); `from` and `to` are dates on `sold_on`", body = SaleListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sale:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, status, or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<SaleListQuery>,
) -> Result<Json<SaleListBody>, UseCaseError> {
    let response = ListSalesUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListSalesRequest {
                page: query.page,
                per_page: query.per_page,
                buyer_id: query.buyer_id,
                product_id: query.product_id,
                harvest_id: query.harvest_id,
                status: query.status,
                from: query.from,
                to: query.to,
                contract_id: query.contract_id,
                ticket_id: query.ticket_id,
                movement_id: query.movement_id,
            },
        )
        .await?;
    Ok(Json(SaleListBody {
        data: response
            .data
            .iter()
            .map(|sale| SaleData::new(sale, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/sales/{id}",
    operation_id = "finance_sale_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The sale's id")),
    responses(
        (status = 200, description = "The sale, with its priced items and its receivable, and its broker's `commission` (`id`, `value`, `status`), `null` without one and for a caller without `commission:read`", body = SaleBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sale:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such sale in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<SaleBody>, UseCaseError> {
    let response = GetSaleUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetSaleRequest { id })
        .await?;
    Ok(Json(SaleBody {
        data: SaleData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    patch,
    path = "/sales/{id}",
    operation_id = "finance_sale_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The sale's id")),
    request_body(
        content = UpdateSaleBody,
        description = "Prices a pending sale: the buyer, and either the buyer's typed price or a sale contract of the buyer for the product and the sale's harvest. With a buyer and every item priced, the sale is priced and its receivable is generated (for a contract a fixar, its items' values join their fixations' receivables)"
    ),
    responses(
        (status = 200, description = "The sale; allocated to a contract with a broker, it earns his commission (`commission`, `null` for a caller without `commission:read`), and leaving a contract undoes the commission it earned there", body = SaleBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sale:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such sale, buyer, or contract in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It, or the contract, changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Not pending (`sale_not_pending`), a contract the sale's buyer is not a buyer of (the principal or an additional buyer), or of another product or kind (`contract_mismatch`), of another harvest (`contract_harvest_mismatch`), or closed (`contract_closed`), a fixation receivable already settled (`title_has_settlements`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateSaleBody>,
) -> Result<Json<SaleBody>, UseCaseError> {
    let response = UpdateSaleUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            UpdateSaleRequest {
                id,
                buyer_id: body.buyer_id,
                price_per_sack: body.price_per_sack,
                contract_id: body.contract_id,
            },
        )
        .await?;
    Ok(Json(SaleBody {
        data: SaleData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    post,
    path = "/sales/{id}/cancel",
    operation_id = "finance_sale_cancel",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The sale's id")),
    responses(
        (status = 200, description = "The sale, canceled: a pending exit that isn't a sale; the names are null", body = SaleBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sale:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such sale in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Not pending (`sale_not_pending`), or a fixation receivable already settled (`title_has_settlements`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn cancel(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<SaleBody>, UseCaseError> {
    let response = CancelSaleUseCase::new(finance.repositories.clone())
        .handle(&actor, CancelSaleRequest { id })
        .await?;
    Ok(Json(SaleBody {
        data: SaleData::new(&response.data, &Labels::default()),
    }))
}
