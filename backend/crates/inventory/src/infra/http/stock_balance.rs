use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::InventoryState;
use crate::application::repositories::traits::stock_balance_repository::SeenBalance;
use crate::application::usecases::Labels;
use crate::application::usecases::stock_balance::dismiss_negative::DismissNegativeBalancesRequest;
use crate::application::usecases::stock_balance::list::ListStockBalancesRequest;
use crate::enterprise::entities::stock_balance::StockBalance;

#[derive(Debug, Serialize, ToSchema)]
pub struct StockBalanceData {
    company_id: Uuid,
    product_id: Uuid,
    #[schema(required = true, example = "Diesel S10")]
    product_name: Option<String>,
    #[schema(required = true, example = "fuel")]
    category: Option<String>,
    #[schema(required = true, example = "diesel_s10")]
    subcategory: Option<String>,
    #[schema(required = true, example = "liter")]
    unit: Option<String>,
    #[schema(required = true)]
    owner_id: Option<Uuid>,
    #[schema(required = true)]
    owner_name: Option<String>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true)]
    harvest_name: Option<String>,
    #[schema(example = 3_000_000)]
    quantity: i64,
    #[schema(example = 1_830_000)]
    value: i64,
    #[schema(required = true, example = 610)]
    average_cost: Option<i64>,
    #[schema(example = false)]
    negative: bool,
}

impl StockBalanceData {
    fn new(balance: &StockBalance, labels: &Labels) -> Self {
        let product = labels.product(balance.product_id());
        Self {
            company_id: balance.company_id(),
            product_id: balance.product_id(),
            product_name: product.map(|product| product.name().to_string()),
            category: product.map(|product| product.category().category().to_string()),
            subcategory: product
                .and_then(|product| product.category().subcategory())
                .map(str::to_string),
            unit: product.map(|product| product.unit().as_str().to_string()),
            owner_id: balance.owner_id(),
            owner_name: balance
                .owner_id()
                .and_then(|id| labels.partner(id))
                .map(str::to_string),
            harvest_id: balance.harvest_id(),
            harvest_name: balance
                .harvest_id()
                .and_then(|id| labels.harvest(id))
                .map(|harvest| harvest.name().to_string()),
            quantity: balance.quantity(),
            value: balance.value(),
            average_cost: product.and_then(|product| balance.average_cost(product)),
            negative: balance.is_negative(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StockBalanceListBody {
    data: Vec<StockBalanceData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StockBalanceListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    product_id: Option<Uuid>,
    owner_id: Option<Uuid>,
    company_stock: Option<bool>,
    harvest_id: Option<Uuid>,
    without_harvest: Option<bool>,
    #[param(example = "grain")]
    category: Option<String>,
    #[param(example = "soybean")]
    subcategory: Option<String>,
    include_zero: Option<bool>,
    negative: Option<bool>,
    /// `true` leaves out the balances of the harvests with a closing in force ("Fechar safra", partial included), which no longer raise warnings; the ones without harvest stay, and a harvest reopened comes back. With `negative=true`, the balances the notice counts. `false`, as without it, answers every harvest.
    exclude_closed_harvests: Option<bool>,
    /// `true` leaves out the negative balances the person asking has dismissed ("Estou ciente", `POST /stock-balances/dismiss-negative`), until they are at least twice as negative as then, or are covered and go below zero again. With `negative=true` and `exclude_closed_harvests=true`, the balances the bell counts. An integration key has dismissed none.
    exclude_dismissed: Option<bool>,
}

#[utoipa::path(
    get,
    path = "/stock-balances",
    operation_id = "inventory_stock_balance_list",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(StockBalanceListQuery),
    responses(
        (status = 200, description = "The company's balances, by product name, then owner and harvest; zero balances only with `include_zero=true`; `company_stock=true` keeps the company's own stock and `without_harvest=true` the stock without harvest; `negative=true` keeps only the balances below zero (a partner's balance of any product, after a ticket exit, a withdrawal, or a purchase beyond the balance; never the company's own stock). `quantity` is in the product's smallest unit and is below zero only for a partner's balance; `negative` is `quantity < 0`; `value` is in cents (0 for grain and for a negative balance); `average_cost` is in cents per kilogram, liter, or unit, rounded half up, and `null` for grain and for an empty or negative balance", body = StockBalanceListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `stock_balance:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, category, sub-item, or filters that exclude each other (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): InventoryState,
    actor: Actor,
    ApiQuery(query): ApiQuery<StockBalanceListQuery>,
) -> Result<Json<StockBalanceListBody>, UseCaseError> {
    let response = usecases
        .list_stock_balances
        .handle(
            &actor,
            ListStockBalancesRequest {
                page: query.page,
                per_page: query.per_page,
                product_id: query.product_id,
                owner_id: query.owner_id,
                company_stock: query.company_stock.unwrap_or(false),
                harvest_id: query.harvest_id,
                without_harvest: query.without_harvest.unwrap_or(false),
                category: query.category,
                subcategory: query.subcategory,
                include_zero: query.include_zero.unwrap_or(false),
                negative: query.negative.unwrap_or(false),
                exclude_closed_harvests: query.exclude_closed_harvests.unwrap_or(false),
                exclude_dismissed: query.exclude_dismissed.unwrap_or(false),
            },
        )
        .await?;
    Ok(Json(StockBalanceListBody {
        data: response
            .data
            .iter()
            .map(|balance| StockBalanceData::new(balance, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SeenBalanceBody {
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    /// The quantity the person saw
    #[schema(maximum = -1, example = -10_000)]
    quantity: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DismissNegativeBalancesBody {
    #[schema(min_items = 1, max_items = 100)]
    balances: Vec<SeenBalanceBody>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NegativeBalanceDismissalData {
    #[schema(example = 2)]
    dismissed: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NegativeBalanceDismissalBody {
    data: NegativeBalanceDismissalData,
}

#[utoipa::path(
    post,
    path = "/stock-balances/dismiss-negative",
    operation_id = "inventory_negative_balance_dismiss",
    tag = "inventory",
    security(("session" = [])),
    request_body(
        content = DismissNegativeBalancesBody,
        description = "`balances` are the ones the notice counted, as read (`negative=true&exclude_closed_harvests=true&exclude_dismissed=true`), so nothing the person has not seen is hidden. Any other field answers 400 `bad_request`"
    ),
    responses(
        (status = 200, description = "\"Estou ciente\": hides from the notice, for this person only, the balances sent that are still below zero, and answers how many; one covered meanwhile, of a closed harvest, or already hidden is skipped, and with none left nothing is written. No balance changes, and `GET /stock-balances` without `exclude_dismissed` still lists them. A balance is counted again once it is at least twice as negative as when it was hidden, or covered (0 or more) and negative again", body = NegativeBalanceDismissalBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `stock_balance:read`, or not a person: an integration key or an assistant connection gets `forbidden`", body = ErrorBody),
        (status = 409, description = "A balance changed at the same time (`conflict`): nothing is hidden", body = ErrorBody),
        (status = 422, description = "No balance or more than 100, or one not below zero (`invalid` on `balances`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn dismiss_negative(
    State(usecases): InventoryState,
    actor: Actor,
    ApiJson(body): ApiJson<DismissNegativeBalancesBody>,
) -> Result<Json<NegativeBalanceDismissalBody>, UseCaseError> {
    let response = usecases
        .dismiss_negative_balances
        .handle(
            &actor,
            DismissNegativeBalancesRequest {
                balances: body
                    .balances
                    .into_iter()
                    .map(|seen| SeenBalance {
                        product_id: seen.product_id,
                        owner_id: seen.owner_id,
                        harvest_id: seen.harvest_id,
                        quantity: seen.quantity,
                    })
                    .collect(),
            },
        )
        .await?;
    Ok(Json(NegativeBalanceDismissalBody {
        data: NegativeBalanceDismissalData {
            dismissed: response.dismissed,
        },
    }))
}
