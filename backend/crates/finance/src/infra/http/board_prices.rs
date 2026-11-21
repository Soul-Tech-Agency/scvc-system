use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::State as FinanceState;
use crate::application::usecases::board_price::get::GetBoardPriceRequest;
use crate::application::usecases::board_price::list::ListBoardPricesRequest;
use crate::application::usecases::board_price::register::RegisterBoardPriceRequest;
use crate::application::usecases::board_price::remove::RemoveBoardPriceRequest;
use crate::enterprise::entities::BoardPrice;

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterBoardPriceBody {
    product_id: Uuid,
    effective_at: Option<DateTime<Utc>>,
    price_per_sack: i64,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListBoardPricesQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    product_id: Option<Uuid>,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
    in_effect_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct BoardPriceData {
    id: Uuid,
    product_id: Uuid,
    effective_at: DateTime<Utc>,
    price_per_sack: i64,
    created_at: DateTime<Utc>,
}

impl From<&BoardPrice> for BoardPriceData {
    fn from(board_price: &BoardPrice) -> Self {
        Self {
            id: board_price.id(),
            product_id: board_price.product_id(),
            effective_at: board_price.effective_at(),
            price_per_sack: board_price.price_per_sack(),
            created_at: board_price.created_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct BoardPriceResponse {
    data: BoardPriceData,
}

impl BoardPriceResponse {
    fn of(board_price: &BoardPrice) -> ApiJson<Self> {
        ApiJson(Self {
            data: board_price.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct BoardPriceListResponse {
    data: Vec<BoardPriceData>,
    meta: PageMeta,
}

#[utoipa::path(
    post, path = "/board-prices", tag = "finance",
    request_body = RegisterBoardPriceBody,
    responses(
        (status = 201, description = "Preço da lousa registrado; as vendas que o esperavam são precificadas", body = BoardPriceResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Produto não encontrado", body = ErrorBody),
        (status = 409, description = "Já há uma lousa do produto nesse momento", body = ErrorBody),
        (status = 422, description = "Dados inválidos ou `product_not_grain`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterBoardPriceBody>,
) -> Result<(StatusCode, ApiJson<BoardPriceResponse>), UseCaseError> {
    let response = usecases
        .register_board_price
        .handle(
            &actor,
            RegisterBoardPriceRequest {
                product_id: body.product_id,
                effective_at: body.effective_at,
                price_per_sack: body.price_per_sack,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, BoardPriceResponse::of(&response.data)))
}

#[utoipa::path(
    get, path = "/board-prices", tag = "finance",
    params(ListBoardPricesQuery),
    responses(
        (status = 200, description = "O histórico da lousa, do mais recente", body = BoardPriceListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Paginação inválida", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list(
    State(usecases): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListBoardPricesQuery>,
) -> Result<ApiJson<BoardPriceListResponse>, UseCaseError> {
    let response = usecases
        .list_board_prices
        .handle(
            &actor,
            ListBoardPricesRequest {
                product_id: query.product_id,
                from: query.from,
                to: query.to,
                in_effect_at: query.in_effect_at,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(BoardPriceListResponse {
        data: response.data.iter().map(BoardPriceData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get, path = "/board-prices/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da lousa")),
    responses(
        (status = 200, description = "O preço da lousa", body = BoardPriceResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<BoardPriceResponse>, UseCaseError> {
    let response = usecases
        .get_board_price
        .handle(&actor, GetBoardPriceRequest { id })
        .await?;
    Ok(BoardPriceResponse::of(&response.data))
}

#[utoipa::path(
    delete, path = "/board-prices/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da lousa")),
    responses(
        (status = 200, description = "Preço da lousa apagado", body = BoardPriceResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 422, description = "`board_price_in_use`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<BoardPriceResponse>, UseCaseError> {
    let response = usecases
        .remove_board_price
        .handle(&actor, RemoveBoardPriceRequest { id })
        .await?;
    Ok(BoardPriceResponse::of(&response.data))
}
