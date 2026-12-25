use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::repositories::traits::card_repository::CardView;
use crate::application::usecases::card::get::{GetCardRequest, GetCardUseCase};
use crate::application::usecases::card::list::{ListCardsRequest, ListCardsUseCase};
use crate::application::usecases::card::register::{RegisterCardRequest, RegisterCardUseCase};
use crate::application::usecases::card::remove::{RemoveCardRequest, RemoveCardUseCase};
use crate::application::usecases::card::update::{UpdateCardRequest, UpdateCardUseCase};

/// A card never has a field for its full number, its CVV or its expiry date (ADR 0053 D2)
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterCardBody {
    /// `debit`
    #[schema(example = "debit")]
    kind: String,
    #[schema(example = "Cartão Exemplo")]
    name: String,
    #[schema(example = "Bandeira Exemplo")]
    brand: String,
    /// The last 4 digits only
    #[schema(example = "0000", pattern = "^[0-9]{4}$")]
    last_digits: String,
    /// The account of kind `bank` the card debits
    bank_account_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateCardBody {
    /// The card's version as read
    #[schema(example = 0)]
    version: Option<i64>,
    name: Option<String>,
    brand: Option<String>,
    /// The last 4 digits only
    #[schema(example = "0000", pattern = "^[0-9]{4}$")]
    last_digits: Option<String>,
    /// For new payments only: the payments already made keep the account they left
    bank_account_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardData {
    id: Uuid,
    #[schema(example = "debit")]
    kind: String,
    #[schema(example = "Cartão Exemplo")]
    name: String,
    #[schema(example = "Bandeira Exemplo")]
    brand: String,
    #[schema(example = "0000")]
    last_digits: String,
    bank_account_id: Uuid,
    #[schema(example = "Banco Exemplo")]
    bank_account_name: String,
    /// Concurrency token for `PATCH /cards/{id}`
    #[schema(example = 0)]
    version: i64,
}

impl From<&CardView> for CardData {
    fn from(view: &CardView) -> Self {
        let card = &view.card;
        Self {
            id: card.id(),
            kind: card.kind().as_str().to_string(),
            name: card.name().to_string(),
            brand: card.brand().to_string(),
            last_digits: card.last_digits().to_string(),
            bank_account_id: card.bank_account_id(),
            bank_account_name: view.bank_account_name.clone(),
            version: card.version(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardBody {
    data: CardData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardListBody {
    data: Vec<CardData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CardListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[utoipa::path(
    post,
    path = "/cards",
    operation_id = "finance_card_register",
    tag = "finance",
    description = "Registers a debit card of the company (ADR 0053). It has no balance: what it pays leaves its bank account. Never send the full number, the CVV or the expiry date.",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterCardBody,
    responses(
        (status = 201, description = "The card", body = CardBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The bank account doesn't exist in the company, or was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another account or card of the company has this name (`account_name_in_use`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`): a kind other than `debit`, `last_digits` other than 4 digits, a full card number in `name` or `brand`, or an account that is not of kind `bank`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterCardBody>,
) -> Result<(StatusCode, Json<CardBody>), UseCaseError> {
    let response = RegisterCardUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            RegisterCardRequest {
                kind: body.kind,
                name: body.name,
                brand: body.brand,
                last_digits: body.last_digits,
                bank_account_id: body.bank_account_id,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(CardBody {
            data: CardData::from(&response.data),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/cards",
    operation_id = "finance_card_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(CardListQuery),
    responses(
        (status = 200, description = "The company's cards not removed, by name. An account of kind `card` is listed in `GET /accounts`, not here", body = CardListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<CardListQuery>,
) -> Result<Json<CardListBody>, UseCaseError> {
    let response = ListCardsUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            ListCardsRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(CardListBody {
        data: response.data.iter().map(CardData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/cards/{id}",
    operation_id = "finance_card_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The card's id")),
    responses(
        (status = 200, description = "The card", body = CardBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such card in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<CardBody>, UseCaseError> {
    let response = GetCardUseCase::new(finance.repositories.clone())
        .handle(&actor, GetCardRequest { id })
        .await?;
    Ok(Json(CardBody {
        data: CardData::from(&response.data),
    }))
}

#[utoipa::path(
    patch,
    path = "/cards/{id}",
    operation_id = "finance_card_update",
    tag = "finance",
    description = "Changes a card. Partial body: only the fields that change; the kind never changes. A new bank account applies to new payments only.",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The card's id")),
    request_body = UpdateCardBody,
    responses(
        (status = 200, description = "The card", body = CardBody),
        (status = 400, description = "Malformed id or body, or an unknown field such as `kind` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The card or the bank account doesn't exist in the company, or was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The card changed since `version`, or at the same time (`conflict`); another account or card of the company has this name (`account_name_in_use`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`), as in `POST /cards`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateCardBody>,
) -> Result<Json<CardBody>, UseCaseError> {
    let response = UpdateCardUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            UpdateCardRequest {
                id,
                version: body.version,
                name: body.name,
                brand: body.brand,
                last_digits: body.last_digits,
                bank_account_id: body.bank_account_id,
            },
        )
        .await?;
    Ok(Json(CardBody {
        data: CardData::from(&response.data),
    }))
}

#[utoipa::path(
    delete,
    path = "/cards/{id}",
    operation_id = "finance_card_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The card's id")),
    responses(
        (status = 204, description = "Removed (soft); the payments made with it keep its name"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such card in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The card changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, UseCaseError> {
    RemoveCardUseCase::new(finance.repositories.clone())
        .handle(&actor, RemoveCardRequest { id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
