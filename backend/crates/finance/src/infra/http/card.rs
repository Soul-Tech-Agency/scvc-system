use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::account::RemoveAccountQuery;
use super::common::{FinanceState, present};
use crate::application::repositories::traits::card_repository::{CardView, CreditView};
use crate::application::usecases::card::get::{GetCardRequest, GetCardUseCase};
use crate::application::usecases::card::list::{ListCardsRequest, ListCardsUseCase};
use crate::application::usecases::card::register::{
    OpeningDebt, RegisterCardRequest, RegisterCardUseCase, RegisterCredit,
};
use crate::application::usecases::card::remove::{RemoveCardRequest, RemoveCardUseCase};
use crate::application::usecases::card::update::{UpdateCardRequest, UpdateCardUseCase};
use crate::enterprise::entities::credit_card::BillFigures;
use crate::enterprise::value_objects::calendar::{parse_month, today};

/// What was already owed on a bill when the card started; not an expense
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct OpeningDebtBody {
    /// The calendar month the bill closes in, `yyyy-MM`
    #[schema(example = "2026-01", pattern = "^[0-9]{4}-[0-9]{2}$")]
    month: String,
    #[schema(example = 15_000)]
    amount: i64,
}

impl OpeningDebtBody {
    pub(super) fn debt(self) -> Result<OpeningDebt, UseCaseError> {
        Ok(OpeningDebt {
            month: parse_month("opening", &self.month)?,
            amount: self.amount,
        })
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterCreditBody {
    #[schema(minimum = 1, maximum = 31, example = 25)]
    closing_day: i16,
    /// Up to the closing day, it is a day of the next month
    #[schema(minimum = 1, maximum = 31, example = 5)]
    due_day: i16,
    /// No purchase is dated before it
    controlled_from: NaiveDate,
    #[schema(example = 500_000)]
    limit: Option<i64>,
    #[serde(default)]
    #[schema(max_items = 99)]
    opening: Vec<OpeningDebtBody>,
}

impl RegisterCreditBody {
    fn input(self) -> Result<RegisterCredit, UseCaseError> {
        Ok(RegisterCredit {
            closing_day: self.closing_day,
            due_day: self.due_day,
            controlled_from: self.controlled_from,
            limit: self.limit,
            opening: self
                .opening
                .into_iter()
                .map(OpeningDebtBody::debt)
                .collect::<Result<_, _>>()?,
        })
    }
}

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
    /// The account of kind `bank` the card debits, or that pays its bills
    bank_account_id: Uuid,
    /// Required for `credit`, refused for `debit`
    credit: Option<RegisterCreditBody>,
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
    /// Credit card: from the bill after the current one
    #[schema(minimum = 1, maximum = 31, example = 25)]
    closing_day: Option<i16>,
    /// Credit card: from the bill after the current one
    #[schema(minimum = 1, maximum = 31, example = 5)]
    due_day: Option<i16>,
    /// Credit card: `null` clears it
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i64>)]
    limit: Option<Option<i64>>,
}

/// A credit card's bill. The printed total is `total - credit_in`
#[derive(Debug, Serialize, ToSchema)]
pub struct CardBillData {
    id: Uuid,
    card_id: Uuid,
    #[schema(example = "Cartão Exemplo")]
    card_name: String,
    closes_on: NaiveDate,
    due_on: NaiveDate,
    /// `open`, `closed`, `paid`, `partially_paid` or `overdue`
    #[schema(example = "open")]
    state: String,
    total: i64,
    paid: i64,
    /// Taken to the next bills
    taken: i64,
    /// The credit received from the bill before
    credit_in: i64,
    open_amount: i64,
}

impl CardBillData {
    pub(super) fn new(figures: &BillFigures, card_name: &str) -> Self {
        Self {
            id: figures.bill.id,
            card_id: figures.bill.card_id,
            card_name: card_name.to_string(),
            closes_on: figures.bill.closes_on,
            due_on: figures.bill.due_on,
            state: figures.state(today()).to_string(),
            total: figures.total,
            paid: figures.paid,
            taken: figures.taken,
            credit_in: figures.credit_in,
            open_amount: figures.open_amount,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CreditData {
    account_id: Uuid,
    /// The latest days; after a change they hold from the bill after the current one
    #[schema(example = 25)]
    closing_day: i16,
    #[schema(example = 5)]
    due_day: i16,
    /// What is owed, never below zero
    owed: i64,
    /// What the card has in credit, zero when it owes: `owed - credit` is minus the account's balance
    credit: i64,
    #[schema(required = true)]
    limit: Option<i64>,
    /// The limit less everything owed; negative above the limit
    #[schema(required = true)]
    available: Option<i64>,
    /// The bill of today; `null` while nothing entered it
    #[schema(required = true)]
    current_bill: Option<CardBillData>,
}

impl CreditData {
    fn new(view: &CreditView, card_name: &str) -> Self {
        let owed = (-view.balance).max(0);
        let limit = view.card.limit();
        Self {
            account_id: view.card.account_id(),
            closing_day: view.card.days().closing(),
            due_day: view.card.days().due(),
            owed,
            credit: view.balance.max(0),
            limit,
            available: limit.map(|limit| limit - owed),
            current_bill: view
                .current_bill
                .as_ref()
                .map(|bill| CardBillData::new(bill, card_name)),
        }
    }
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
    /// `null` for a debit card
    #[schema(required = true)]
    credit: Option<CreditData>,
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
            credit: view
                .credit
                .as_ref()
                .map(|credit| CreditData::new(credit, card.name())),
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
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per card, sent again with every retry of the same request. For 7 days, the same key and body answer the card the first request saved, and save nothing")),
    request_body = RegisterCardBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the card the first request saved, as it is now; nothing is saved", body = CardBody),
        (status = 201, description = "The card", body = CardBody),
        (status = 400, description = "Malformed request or `Idempotency-Key`, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The bank account doesn't exist in the company, or was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another account or card of the company has this name (`account_name_in_use`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`): a kind other than `debit`, `last_digits` other than 4 digits, a full card number in `name` or `brand`, an account that is not of kind `bank`, or `credit` with a debit card; the `Idempotency-Key` already saved a record with another body, or the card changed since and the caller lacks `account:read` (`idempotency_key_reused`); the card was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterCardBody>,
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
                credit: body.credit.map(RegisterCreditBody::input).transpose()?,
                retry,
            },
        )
        .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((
        status,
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
    description = "Changes a card. Partial body: only the fields that change; the kind never changes. A new bank account applies to new payments only. A credit card's new days apply from the bill after the current one, and re-date the later bills.",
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
        (status = 422, description = "Invalid data (`invalid`, with `field`), as in `POST /cards`; the days or the limit of a debit card", body = ErrorBody),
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
                closing_day: body.closing_day,
                due_day: body.due_day,
                limit: body.limit,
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
    params(
        ("id" = Uuid, Path, description = "The card's id"),
        RemoveAccountQuery,
    ),
    responses(
        (status = 204, description = "Removed (soft); the payments made with it keep its name"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such card in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The card changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A credit card with something owed or in credit (`card_has_balance`), or its account has closed months and the caller is not an owner confirming with `confirm_closed_months` (`account_has_closed_months`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<RemoveAccountQuery>,
) -> Result<StatusCode, UseCaseError> {
    RemoveCardUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            RemoveCardRequest {
                id,
                confirm_closed_months: query.confirm_closed_months,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
