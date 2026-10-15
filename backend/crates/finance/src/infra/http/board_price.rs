use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::usecases::Labels;
use crate::application::usecases::board_price::get::{GetBoardPriceRequest, GetBoardPriceUseCase};
use crate::application::usecases::board_price::list::{
    ListBoardPricesRequest, ListBoardPricesUseCase,
};
use crate::application::usecases::board_price::register::{
    RegisterBoardPriceRequest, RegisterBoardPriceUseCase,
};
use crate::application::usecases::board_price::remove::{
    RemoveBoardPriceRequest, RemoveBoardPriceUseCase,
};
use crate::enterprise::entities::board_price::BoardPrice;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterBoardPriceBody {
    product_id: Uuid,
    #[schema(example = "2026-03-10T08:00:00-03:00")]
    effective_at: Option<DateTime<Utc>>,
    #[schema(example = 12_000)]
    price_per_sack: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BoardPriceData {
    id: Uuid,
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    effective_at: DateTime<Utc>,
    #[schema(example = 12_000)]
    price_per_sack: i64,
    created_at: DateTime<Utc>,
}

impl BoardPriceData {
    fn new(entry: &BoardPrice, labels: &Labels) -> Self {
        Self {
            id: entry.id(),
            product_id: entry.product_id(),
            product_name: labels
                .product(entry.product_id())
                .map(|product| product.name.clone()),
            effective_at: entry.effective_at(),
            price_per_sack: entry.price_per_sack(),
            created_at: entry.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BoardPriceBody {
    data: BoardPriceData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BoardPriceListBody {
    data: Vec<BoardPriceData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct BoardPriceListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    product_id: Option<Uuid>,
    #[param(example = "2026-03-01T00:00:00-03:00")]
    from: Option<DateTime<Utc>>,
    #[param(example = "2026-03-31T23:59:59-03:00")]
    to: Option<DateTime<Utc>>,
    #[param(example = "2026-03-10T11:00:00-03:00")]
    in_effect_at: Option<DateTime<Utc>>,
    #[param(example = "2026-03-10")]
    in_effect_on: Option<NaiveDate>,
}

#[utoipa::path(
    post,
    path = "/board-prices",
    operation_id = "finance_board_price_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = RegisterBoardPriceBody,
        description = "A new lousa entry: the price per saca of a grain from `effective_at` on (default now; never in the future). Entries never change: a new price is a new entry"
    ),
    responses(
        (status = 201, description = "The entry; the sales to producers waiting for a lousa in effect at their moment are priced with it", body = BoardPriceBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `board_price:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The product doesn't exist in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another entry of the product takes effect at the same moment (`board_price_exists`), or a priced sale changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A product outside `Grain` (`product_not_grain`), or invalid data (`invalid`, with `field`), such as a moment in the future", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterBoardPriceBody>,
) -> Result<(StatusCode, Json<BoardPriceBody>), UseCaseError> {
    let response =
        RegisterBoardPriceUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                RegisterBoardPriceRequest {
                    product_id: body.product_id,
                    effective_at: body.effective_at,
                    price_per_sack: body.price_per_sack,
                },
            )
            .await?;
    Ok((
        StatusCode::CREATED,
        Json(BoardPriceBody {
            data: BoardPriceData::new(&response.data, &response.labels),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/board-prices",
    operation_id = "finance_board_price_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(BoardPriceListQuery),
    responses(
        (status = 200, description = "The lousa's history, latest first (`effective_at`, then `id`). `from` and `to` bound `effective_at`; `in_effect_at` keeps, for each product, the entry in effect at that moment; `in_effect_on` keeps the entries in effect at some moment of that date in Brasília time (the one in effect when the day starts and those that took effect during it), the ones a purchase of that date may name", body = BoardPriceListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `board_price:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<BoardPriceListQuery>,
) -> Result<Json<BoardPriceListBody>, UseCaseError> {
    let response = ListBoardPricesUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListBoardPricesRequest {
                page: query.page,
                per_page: query.per_page,
                product_id: query.product_id,
                from: query.from,
                to: query.to,
                in_effect_at: query.in_effect_at,
                in_effect_on: query.in_effect_on,
            },
        )
        .await?;
    Ok(Json(BoardPriceListBody {
        data: response
            .data
            .iter()
            .map(|entry| BoardPriceData::new(entry, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/board-prices/{id}",
    operation_id = "finance_board_price_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The entry's id")),
    responses(
        (status = 200, description = "The lousa entry", body = BoardPriceBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `board_price:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such entry in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<BoardPriceBody>, UseCaseError> {
    let response = GetBoardPriceUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetBoardPriceRequest { id })
        .await?;
    Ok(Json(BoardPriceBody {
        data: BoardPriceData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    delete,
    path = "/board-prices/{id}",
    operation_id = "finance_board_price_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The entry's id")),
    responses(
        (status = 200, description = "The entry as it was before it was deleted; the product name is null", body = BoardPriceBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `board_price:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such entry in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "A purchase or sale used it at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A purchase or sale used it (`board_price_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<BoardPriceBody>, UseCaseError> {
    let response = RemoveBoardPriceUseCase::new(finance.repositories.clone())
        .handle(&actor, RemoveBoardPriceRequest { id })
        .await?;
    Ok(Json(BoardPriceBody {
        data: BoardPriceData::new(&response.data, &Labels::default()),
    }))
}
