use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, ValueLeftData};
use crate::application::usecases::harvest_closing::close::{
    CloseHarvestRequest, CloseHarvestUseCase,
};
use crate::application::usecases::harvest_closing::get::{
    GetHarvestClosingRequest, GetHarvestClosingUseCase,
};
use crate::application::usecases::harvest_closing::list::{
    ListHarvestClosingsRequest, ListHarvestClosingsUseCase,
};
use crate::application::usecases::harvest_closing::preview::{
    OutsideStock, PreviewHarvestClosingRequest, PreviewHarvestClosingUseCase,
};
use crate::application::usecases::harvest_closing::reopen::{
    ReopenHarvestClosingRequest, ReopenHarvestClosingUseCase,
};
use crate::application::usecases::harvest_closing::{
    ClosingInput, ClosingOwnerView, ClosingProductView, ClosingTicketView, ClosingView,
};
use crate::enterprise::entities::harvest_closing::{ClosingOwner, RefusedLoad};
use crate::enterprise::value_objects::owner_group::{OwnerGroup, is_owing};

#[derive(Debug, Serialize, ToSchema)]
pub struct ClosingOwnerData {
    product_id: Uuid,
    #[schema(required = true)]
    owner_id: Option<Uuid>,
    #[schema(required = true, example = "Magno Antonio Moreira Lemos")]
    owner_name: Option<String>,
    #[schema(example = 1_105_800_000)]
    quantity: i64,
    #[schema(example = "house")]
    group: String,
}

impl From<&ClosingOwnerView> for ClosingOwnerData {
    fn from(view: &ClosingOwnerView) -> Self {
        Self {
            product_id: view.owner.product_id,
            owner_id: view.owner.owner_id,
            owner_name: view.owner_name.clone(),
            quantity: view.owner.quantity,
            group: view.owner.group.as_str().to_string(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ClosingTicketData {
    ticket_id: Uuid,
    product_id: Uuid,
    #[schema(required = true, example = "1201")]
    ticket_scale_code: Option<String>,
    #[schema(example = 15_000_000)]
    quantity: i64,
    second_weighing_at: DateTime<Utc>,
    #[schema(required = true)]
    customer_id: Option<Uuid>,
    #[schema(required = true, example = "Agro Comércio")]
    customer_name: Option<String>,
    /// `lacks_entry` or `left_out` (unticked); `null` when posted
    #[schema(required = true, example = "lacks_entry")]
    refused: Option<&'static str>,
}

impl From<&ClosingTicketView> for ClosingTicketData {
    fn from(view: &ClosingTicketView) -> Self {
        Self {
            ticket_id: view.ticket.ticket_id,
            product_id: view.ticket.product_id,
            ticket_scale_code: view.scale_code.clone(),
            quantity: view.ticket.quantity,
            second_weighing_at: view.ticket.second_weighing_at,
            customer_id: view.ticket.customer_id,
            customer_name: view.customer_name.clone(),
            refused: view.ticket.refused.map(RefusedLoad::as_str),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ClosingProductData {
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(example = 240_000_000)]
    bought: i64,
    bought_unpriced: i64,
    #[schema(required = true, example = 11_550)]
    average_purchase_price: Option<i64>,
    #[schema(example = 240_000_000)]
    sold: i64,
    sold_unpriced: i64,
    #[schema(required = true, example = 12_025)]
    average_sale_price: Option<i64>,
    #[schema(required = true, example = 475)]
    gain_per_sack: Option<i64>,
    #[schema(required = true, example = 1_900_000)]
    gross_result: Option<i64>,
    to_deliver: i64,
    to_receive: i64,
    company_stock: i64,
    #[schema(example = 30_000_000)]
    uncovered: i64,
    carried_surplus_quantity: i64,
    carried_surplus_value: i64,
    #[schema(example = 20_799_000)]
    surplus_quantity: i64,
    #[schema(required = true, example = 12_000)]
    surplus_price_per_sack: Option<i64>,
    #[schema(required = true, example = 4_159_800)]
    surplus_value: Option<i64>,
    #[schema(required = true, example = "requested")]
    surplus_status: Option<String>,
    #[schema(required = true)]
    surplus_movement_id: Option<Uuid>,
    #[schema(required = true)]
    surplus_rejection_code: Option<String>,
    /// Grams beyond the stock short of an entry; `null` when they are sobra técnica.
    #[schema(required = true, example = 5_799_000)]
    missing_quantity: Option<i64>,
    #[schema(required = true)]
    owners: Option<Vec<ClosingOwnerData>>,
    #[schema(required = true)]
    house_total: Option<i64>,
    #[schema(required = true)]
    third_party_total: Option<i64>,
    #[schema(required = true, example = -3_600_000)]
    owing_total: Option<i64>,
    #[schema(required = true)]
    silo_total: Option<i64>,
    tickets: Vec<ClosingTicketData>,
}

impl ClosingProductData {
    fn new(view: &ClosingProductView, closing: &ClosingView) -> Self {
        let product = &view.product;
        let figures = &product.figures;
        let surplus = &product.surplus;
        let owners: Option<Vec<ClosingOwnerData>> = closing.owners.as_ref().map(|owners| {
            owners
                .iter()
                .filter(|owner| owner.owner.product_id == product.product_id)
                .map(Into::into)
                .collect()
        });
        let total = |counts: &dyn Fn(&ClosingOwner) -> bool| {
            closing.owners.as_ref().map(|owners| {
                owners
                    .iter()
                    .map(|owner| &owner.owner)
                    .filter(|owner| owner.product_id == product.product_id && counts(owner))
                    .map(|owner| owner.quantity)
                    .sum::<i64>()
            })
        };
        let group_total = |group: OwnerGroup| {
            total(&|owner| owner.group == group && !is_owing(owner.owner_id, owner.quantity))
        };
        Self {
            product_id: product.product_id,
            product_name: view.product_name.clone(),
            bought: figures.bought,
            bought_unpriced: figures.bought_unpriced,
            average_purchase_price: figures.average_purchase_price,
            sold: figures.sold,
            sold_unpriced: figures.sold_unpriced,
            average_sale_price: figures.average_sale_price,
            gain_per_sack: figures.gain_per_sack,
            gross_result: figures.gross_result,
            to_deliver: figures.to_deliver,
            to_receive: figures.to_receive,
            company_stock: figures.company_stock,
            uncovered: figures.uncovered,
            carried_surplus_quantity: product.carried_surplus_quantity,
            carried_surplus_value: product.carried_surplus_value,
            surplus_quantity: surplus.quantity,
            surplus_price_per_sack: surplus.price_per_sack,
            surplus_value: surplus.known_value(),
            surplus_status: surplus.status.map(|status| status.as_str().to_string()),
            surplus_movement_id: surplus.movement_id,
            surplus_rejection_code: surplus.rejection_code.clone(),
            missing_quantity: product.missing_quantity,
            owners,
            house_total: group_total(OwnerGroup::House),
            third_party_total: group_total(OwnerGroup::ThirdParty),
            owing_total: total(&|owner| is_owing(owner.owner_id, owner.quantity)),
            silo_total: total(&|_| true),
            tickets: closing
                .tickets
                .iter()
                .filter(|ticket| ticket.ticket.product_id == product.product_id)
                .map(Into::into)
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ClosingTotals {
    bought: i64,
    sold: i64,
    #[schema(required = true)]
    owing_total: Option<i64>,
    #[schema(required = true)]
    silo_total: Option<i64>,
    #[schema(required = true, example = 6_059_800)]
    total_result: Option<i64>,
}

fn totals(view: &ClosingView) -> ClosingTotals {
    let products = view.closing.products();
    ClosingTotals {
        bought: products.iter().map(|product| product.figures.bought).sum(),
        sold: products.iter().map(|product| product.figures.sold).sum(),
        owing_total: view.owners.as_ref().map(|owners| {
            owners
                .iter()
                .map(|owner| &owner.owner)
                .filter(|owner| is_owing(owner.owner_id, owner.quantity))
                .map(|owner| owner.quantity)
                .sum()
        }),
        silo_total: view
            .owners
            .as_ref()
            .map(|owners| owners.iter().map(|owner| owner.owner.quantity).sum()),
        total_result: view.closing.total_result(),
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestClosingData {
    id: Uuid,
    harvest_id: Uuid,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    #[schema(required = true)]
    harvest_starts_on: Option<NaiveDate>,
    #[schema(required = true)]
    harvest_ends_on: Option<NaiveDate>,
    #[schema(example = "closed")]
    status: String,
    partial: bool,
    /// Something entered or left the harvest's stock after this closing in force
    outdated: bool,
    closed_at: DateTime<Utc>,
    closed_by: Uuid,
    #[schema(required = true, example = "Magno Antonio Moreira Lemos")]
    closed_by_name: Option<String>,
    #[schema(required = true)]
    reopened_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    reopened_by: Option<Uuid>,
    #[schema(required = true)]
    reopened_by_name: Option<String>,
    #[schema(required = true)]
    reopen_reason: Option<String>,
    products: Vec<ClosingProductData>,
    totals: ClosingTotals,
    #[schema(required = true, example = 6_059_800)]
    total_result: Option<i64>,
}

impl From<&ClosingView> for HarvestClosingData {
    fn from(view: &ClosingView) -> Self {
        let closing = &view.closing;
        Self {
            id: closing.id(),
            harvest_id: closing.harvest_id(),
            harvest_name: view.harvest_name.clone(),
            harvest_starts_on: view.harvest_starts_on,
            harvest_ends_on: view.harvest_ends_on,
            status: closing.status().as_str().to_string(),
            partial: closing.partial(),
            outdated: view.outdated,
            closed_at: closing.closed_at(),
            closed_by: closing.closed_by(),
            closed_by_name: view.closed_by_name.clone(),
            reopened_at: closing.reopened_at(),
            reopened_by: closing.reopened_by(),
            reopened_by_name: view.reopened_by_name.clone(),
            reopen_reason: closing.reopen_reason().map(str::to_string),
            products: view
                .products
                .iter()
                .map(|product| ClosingProductData::new(product, view))
                .collect(),
            totals: totals(view),
            total_result: closing.total_result(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OutsideStockData {
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2024/25")]
    harvest_name: Option<String>,
    #[schema(example = 6_000_000)]
    quantity: i64,
    /// Sem safra, or in a harvest that started before this one
    earlier: bool,
}

impl From<&OutsideStock> for OutsideStockData {
    fn from(stock: &OutsideStock) -> Self {
        Self {
            harvest_id: stock.harvest.as_ref().map(|harvest| harvest.id),
            harvest_name: stock.harvest.as_ref().map(|harvest| harvest.name.clone()),
            quantity: stock.quantity,
            earlier: stock.earlier,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PreviewProductData {
    #[serde(flatten)]
    product: ClosingProductData,
    #[schema(required = true)]
    board_price_id: Option<Uuid>,
    #[schema(required = true, example = 12_000)]
    price_per_sack: Option<i64>,
    /// The company's grain of the product that this harvest's account doesn't use: sem safra, or in another harvest already started; `null` without `stock_balance:read`
    #[schema(required = true)]
    outside_stock: Option<Vec<OutsideStockData>>,
    to_deliver_by_value: ValueLeftData,
    to_receive_by_value: ValueLeftData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestClosingPreviewData {
    harvest_id: Uuid,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    #[schema(required = true)]
    harvest_starts_on: Option<NaiveDate>,
    #[schema(required = true)]
    harvest_ends_on: Option<NaiveDate>,
    partial: bool,
    products: Vec<PreviewProductData>,
    /// The refused tickets left out: each may redo one deleted at the scale and not reviewed yet
    #[schema(example = 0)]
    tickets_in_review: usize,
    /// The harvest's tickets typed by hand that wait for approval: a closing goes without them
    #[schema(example = 0)]
    tickets_awaiting_approval: i64,
    totals: ClosingTotals,
    #[schema(required = true, example = 6_059_800)]
    total_result: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestClosingBody {
    data: HarvestClosingData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestClosingPreviewBody {
    data: HarvestClosingPreviewData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestClosingListBody {
    data: Vec<HarvestClosingData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HarvestClosingPreviewQuery {
    #[param(value_type = Uuid)]
    harvest_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HarvestClosingListQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    harvest_id: Option<Uuid>,
    #[param(example = "closed")]
    status: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ClosingProductBody {
    product_id: Uuid,
    #[schema(example = "missing_entry")]
    beyond_stock: Option<String>,
    #[schema(example = 20_799_000)]
    beyond_stock_quantity: Option<i64>,
    #[schema(example = 12_000)]
    surplus_price_per_sack: Option<i64>,
    #[serde(default)]
    excluded_ticket_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CloseHarvestBody {
    #[schema(value_type = Uuid)]
    harvest_id: Option<Uuid>,
    #[serde(default)]
    products: Vec<ClosingProductBody>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReopenHarvestClosingBody {
    #[schema(example = "Compra de 200 sc registrada depois do fechamento")]
    reason: String,
}

#[utoipa::path(
    get,
    path = "/harvest-closings/preview",
    operation_id = "finance_harvest_closing_preview",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(HarvestClosingPreviewQuery),
    responses(
        (status = 200, description = "What a closing of the harvest would keep now, writing nothing: the position's figures per grain product, the company's own-stock exits the stock refused for lack of balance (`tickets`, weighed from the harvest's start to now, with their buyer; `tickets_in_review` counts the ones left out because the old ticket each may redo, deleted at the scale, wasn't reviewed), `missing_quantity` = the tickets' final weight minus the company's own balance, which adds when it is negative: grain that went out beyond the stock, sent to close as `beyond_stock_quantity`, less the tickets left out. `surplus_quantity` is 0 and `total_result` and `totals.total_result` are `null`. `board_price_id` and `price_per_sack` are the lousa in effect, the sobra's suggested price, or `null`. `to_deliver_by_value` and `to_receive_by_value` are what the open contracts by value still lack, in no quantity. `partial` is true with unpriced purchases or sales. `owners` and their totals only for the owner or a member who also has `stock_balance:read`. Quantities in grams, money in cents", body = HarvestClosingPreviewBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `harvest_closing:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such harvest in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "The harvest has a closing in force (`harvest_already_closed`), or no `harvest_id` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn preview(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<HarvestClosingPreviewQuery>,
) -> Result<Json<HarvestClosingPreviewBody>, UseCaseError> {
    let response =
        PreviewHarvestClosingUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                PreviewHarvestClosingRequest {
                    harvest_id: query.harvest_id,
                },
            )
            .await?;
    let view = &response.data;
    let undecided = view
        .closing
        .products()
        .iter()
        .any(|product| product.missing_quantity > Some(0));
    let total_result = view.closing.total_result().filter(|_| !undecided);
    let position_of = |product: &ClosingProductView| {
        response
            .positions
            .get(&product.product.product_id)
            .copied()
            .unwrap_or_default()
    };
    Ok(Json(HarvestClosingPreviewBody {
        data: HarvestClosingPreviewData {
            harvest_id: view.closing.harvest_id(),
            harvest_name: view.harvest_name.clone(),
            harvest_starts_on: view.harvest_starts_on,
            harvest_ends_on: view.harvest_ends_on,
            partial: view.closing.partial(),
            products: view
                .products
                .iter()
                .map(|product| PreviewProductData {
                    product: ClosingProductData::new(product, view),
                    board_price_id: product.board_price.as_ref().map(|lousa| lousa.id()),
                    price_per_sack: product
                        .board_price
                        .as_ref()
                        .map(|lousa| lousa.price_per_sack()),
                    outside_stock: response.outside_stock.as_ref().map(|outside| {
                        outside
                            .get(&product.product.product_id)
                            .into_iter()
                            .flatten()
                            .map(OutsideStockData::from)
                            .collect()
                    }),
                    to_deliver_by_value: position_of(product).to_deliver_by_value.into(),
                    to_receive_by_value: position_of(product).to_receive_by_value.into(),
                })
                .collect(),
            tickets_in_review: response.tickets_in_review,
            tickets_awaiting_approval: response.tickets_awaiting_approval,
            totals: ClosingTotals {
                total_result,
                ..totals(view)
            },
            total_result,
        },
    }))
}

#[utoipa::path(
    post,
    path = "/harvest-closings",
    operation_id = "finance_harvest_closing_close",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body = CloseHarvestBody,
    responses(
        (status = 201, description = "The closing kept: the harvest's figures at this moment, never recomputed, and its sobra técnica. `products` carries, for each product with grain beyond the stock (the preview's `missing_quantity`), of any kind of grain, `beyond_stock`: `technical_surplus`, the owner only, with its `surplus_price_per_sack`; or `missing_entry`, which records no sobra and leaves its loads refused, with `missing_quantity`. With it goes `beyond_stock_quantity`, the grams beyond the stock seen before closing, the loads left out not counted (absent, 0). It also carries the proposed tickets left out (`excluded_ticket_ids`, which stay refused). A sobra above 0 is `requested` until the stock records it (`recorded`, with `surplus_movement_id`) or refuses it (`rejected`, with `surplus_rejection_code`). `status` `closed`; `total_result` adds the gross results and the sobras", body = HarvestClosingBody),
        (status = 400, description = "Malformed body (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `harvest_closing:create`, or `technical_surplus` from someone who isn't an owner (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such harvest in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another closing of the harvest was saved at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The harvest has a closing in force (`harvest_already_closed`); grain beyond the stock without `beyond_stock` or with another value (`invalid`, field `products.<index>.beyond_stock`, or `products` when the product wasn't sent); a `beyond_stock_quantity` that isn't what the server computes now (`invalid`, field `products.<index>.beyond_stock`: read the preview again), nothing saved; a sobra without a price above 0 (`invalid`, field `products.<index>.surplus_price_per_sack`); a left-out id that isn't a proposed ticket (`invalid`, field `products.<index>.excluded_ticket_ids`); a product given twice (`invalid`, field `products.<index>.product_id`); more than 100 products (`invalid`, field `products`); no `harvest_id` (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn close(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<CloseHarvestBody>,
) -> Result<(StatusCode, Json<HarvestClosingBody>), UseCaseError> {
    let response = CloseHarvestUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            CloseHarvestRequest {
                harvest_id: body.harvest_id,
                products: body
                    .products
                    .into_iter()
                    .map(|product| ClosingInput {
                        product_id: product.product_id,
                        beyond_stock: product.beyond_stock,
                        beyond_stock_quantity: product.beyond_stock_quantity,
                        surplus_price_per_sack: product.surplus_price_per_sack,
                        excluded_ticket_ids: product.excluded_ticket_ids,
                    })
                    .collect(),
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(HarvestClosingBody {
            data: (&response.data).into(),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/harvest-closings",
    operation_id = "finance_harvest_closing_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(HarvestClosingListQuery),
    responses(
        (status = 200, description = "The company's closings, the one in force and the reopened ones, newest first (`closed_at`, then `id`); `status` is `closed` or `reopened`", body = HarvestClosingListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `finance_report:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or status (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<HarvestClosingListQuery>,
) -> Result<Json<HarvestClosingListBody>, UseCaseError> {
    let response =
        ListHarvestClosingsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListHarvestClosingsRequest {
                    harvest_id: query.harvest_id,
                    status: query.status,
                    page: query.page,
                    per_page: query.per_page,
                },
            )
            .await?;
    Ok(Json(HarvestClosingListBody {
        data: response.data.iter().map(Into::into).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/harvest-closings/{id}",
    operation_id = "finance_harvest_closing_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The closing's id")),
    responses(
        (status = 200, description = "The closing, as it was kept", body = HarvestClosingBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `finance_report:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such closing in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<HarvestClosingBody>, UseCaseError> {
    let response =
        GetHarvestClosingUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, GetHarvestClosingRequest { id })
            .await?;
    Ok(Json(HarvestClosingBody {
        data: (&response.data).into(),
    }))
}

#[utoipa::path(
    post,
    path = "/harvest-closings/{id}/reopen",
    operation_id = "finance_harvest_closing_reopen",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The closing's id")),
    request_body = ReopenHarvestClosingBody,
    responses(
        (status = 200, description = "The closing, reopened and kept as history; the sobra and its sales stay; the harvest can be closed again", body = HarvestClosingBody),
        (status = 400, description = "Malformed body (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the owner reopens (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such closing in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Already reopened (`harvest_closing_reopened`), its sobra is still waiting for the stock (`harvest_closing_surplus_pending`), or a reason under 10 characters or over the technical ceiling of 500 (`invalid`, field `reason`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reopen(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ReopenHarvestClosingBody>,
) -> Result<Json<HarvestClosingBody>, UseCaseError> {
    let response =
        ReopenHarvestClosingUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ReopenHarvestClosingRequest {
                    id,
                    reason: body.reason,
                },
            )
            .await?;
    Ok(Json(HarvestClosingBody {
        data: (&response.data).into(),
    }))
}
