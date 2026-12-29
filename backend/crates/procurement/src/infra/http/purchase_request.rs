use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::Deserialize;
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{
    NamesBody, ProcurementState, PurchaseRequestBody, PurchaseRequestListBody,
    PurchaseRequestListItemData, REQUEST, present,
};
use crate::application::usecases::purchase_request::approve::{
    ApprovePurchaseRequestRequest, ApprovePurchaseRequestUseCase,
};
use crate::application::usecases::purchase_request::buy::{
    BuyPurchaseRequestRequest, BuyPurchaseRequestUseCase,
};
use crate::application::usecases::purchase_request::cancel::{
    CancelPurchaseRequestRequest, CancelPurchaseRequestUseCase,
};
use crate::application::usecases::purchase_request::choose::{
    ChoosePurchaseRequestRequest, ChoosePurchaseRequestUseCase,
};
use crate::application::usecases::purchase_request::get::{
    GetPurchaseRequestRequest, GetPurchaseRequestUseCase,
};
use crate::application::usecases::purchase_request::list::{
    ListPurchaseRequestsRequest, ListPurchaseRequestsUseCase,
};
use crate::application::usecases::purchase_request::mark::{MarkQuoteRequest, MarkQuoteUseCase};
use crate::application::usecases::purchase_request::person_names::{
    PersonNamesRequest, PersonNamesUseCase,
};
use crate::application::usecases::purchase_request::register::{
    FirstQuote, RegisterPurchaseRequestRequest, RegisterPurchaseRequestUseCase,
};
use crate::application::usecases::purchase_request::reject::{
    RejectPurchaseRequestRequest, RejectPurchaseRequestUseCase,
};
use crate::application::usecases::purchase_request::undo_buy::{UndoBuyRequest, UndoBuyUseCase};
use crate::application::usecases::purchase_request::undo_choice::{
    UndoChoiceRequest, UndoChoiceUseCase,
};
use crate::application::usecases::purchase_request::unmark::{
    UnmarkQuoteRequest, UnmarkQuoteUseCase,
};
use crate::application::usecases::purchase_request::update::{
    UpdatePurchaseRequestRequest, UpdatePurchaseRequestUseCase,
};
use crate::enterprise::entities::quote::QuoteDetails;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FirstQuoteBody {
    #[schema(example = "Loja A")]
    store_name: Option<String>,
    #[schema(example = 25_000)]
    product_unit_price: i64,
    #[schema(example = 0)]
    service_unit_price: i64,
    #[schema(example = "https://loja-a.example/modelo-1")]
    link: Option<String>,
    #[schema(example = "Modelo 1")]
    model: Option<String>,
    #[schema(value_type = Option<String>, example = "2")]
    quantity: Option<Decimal>,
    #[schema(example = 8_000)]
    freight: Option<i64>,
    notes: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterPurchaseRequestBody {
    task_id: Option<Uuid>,
    #[schema(example = "2026-10-14")]
    requested_on: Option<NaiveDate>,
    #[schema(example = "Cimento CP-II 50 kg")]
    item: Option<String>,
    product_id: Option<Uuid>,
    #[schema(value_type = Option<String>, example = "10")]
    quantity: Option<Decimal>,
    #[schema(example = "bag")]
    unit: Option<String>,
    #[schema(example = "Zé (oficina)")]
    requested_by: Option<String>,
    notes: Option<String>,
    quote: Option<FirstQuoteBody>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePurchaseRequestBody {
    #[schema(example = 3)]
    version: Option<i64>,
    requested_on: Option<NaiveDate>,
    item: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    product_id: Option<Option<Uuid>>,
    #[schema(value_type = Option<String>, example = "12")]
    quantity: Option<Decimal>,
    unit: Option<String>,
    requested_by: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    notes: Option<Option<String>>,
    bought_on: Option<NaiveDate>,
    bought_by: Option<String>,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct VersionBody {
    #[schema(example = 3)]
    version: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MarkBody {
    #[schema(example = 3)]
    version: Option<i64>,
    quote_id: Uuid,
    #[schema(example = "Entrega no mesmo dia")]
    reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ChooseBody {
    #[schema(example = 3)]
    version: Option<i64>,
    quote_id: Option<Uuid>,
    #[schema(example = "Agropecuária São José")]
    store_name: Option<String>,
    #[schema(example = 38_000)]
    amount: Option<i64>,
    #[schema(example = "Entrega no mesmo dia")]
    reason: Option<String>,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct DecisionBody {
    #[schema(example = 3)]
    version: Option<i64>,
    #[schema(example = "Compre na Loja B")]
    note: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BuyBody {
    #[schema(example = 3)]
    version: Option<i64>,
    quote_id: Option<Uuid>,
    #[schema(example = "Agropecuária São José")]
    store_name: Option<String>,
    #[schema(example = 38_000)]
    amount: Option<i64>,
    reason: Option<String>,
    #[schema(example = "2026-10-15")]
    bought_on: Option<NaiveDate>,
    #[schema(example = "Marcelino")]
    bought_by: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CancelBody {
    #[schema(example = 3)]
    version: Option<i64>,
    #[schema(example = "Não precisa mais")]
    reason: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PurchaseRequestListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "waiting,quoting")]
    status: Option<String>,
    pending_expense: Option<bool>,
    #[param(example = "2026-10-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-10-31")]
    to: Option<NaiveDate>,
    #[param(example = "Zé (oficina)")]
    requested_by: Option<String>,
    product_id: Option<Uuid>,
    task_id: Option<Uuid>,
    #[param(example = "12/2026")]
    search: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct NamesQuery {
    #[param(example = "constru")]
    pub search: Option<String>,
}

#[utoipa::path(
    post,
    path = "/purchase-requests",
    operation_id = "procurement_purchase_request_register",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per request, sent again with every retry of the same request. For 7 days, the same key and body answer the request the first request saved, and save nothing")),
    request_body(
        content = RegisterPurchaseRequestBody,
        description = "One item or service: `item` (what is needed), `product_id` (optional: a stock product of the company outside grain), `quantity` (a decimal string greater than 0 with up to 3 places), `unit` (`unit`, `piece`, `pair`, `set`, `box`, `pack`, `bale`, `bag`, `roll`, `bar`, `can`, `gallon`, `bucket`, `meter`, `square_meter`, `cubic_meter`, `liter`, `kilogram`, `ton`, `hour`, `day`, or `service`), `requested_by` (who asked, typed), `requested_on` (defaults to today in Brasília time, never in the future), `notes` (optional), `task_id` (optional: the task the request is born in, one the caller can open; it never changes), and `quote` (optional: the first quote, as in `procurement_quote_register` without `version`, saved in the same transaction: a refused quote leaves no request and spends no number)"
    ),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the whole request as it is now, with the request the first request saved; nothing is saved", body = PurchaseRequestBody),
        (status = 201, description = "The request, `Aguardando` (`waiting`), or `Em cotação` (`quoting`) with a quote, with the company's next number of the year of the registration in Brasília time (`012/2026`). The whole request as in `procurement_purchase_request_get`", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `purchase_request:create`, or without `quote:create` when `quote` comes: a request outside a task he is responsible for; also a task he can't open or that doesn't exist (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such product, or, for who has `task:read`, no such task in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The next number was taken at the same time too often (`conflict`)", body = ErrorBody),
        (status = 422, description = "A grain product (`product_is_grain`), a task that already has 20 requests, canceled ones included, when the caller acts only as its responsible (`task_request_limit`), or invalid data (`invalid`, with `field`): no item, a quantity of 0 or less or with more than 3 places, a unit outside the list, no one who asked, a date in the future, or a text with a control character or above 200 characters; on the first quote as in `procurement_quote_register`, with the field prefixed (`quote.link`); the `Idempotency-Key` was already used in another request, or in one the caller can't read (`idempotency_key_reused`)", body = ErrorBody),
        (status = 429, description = "More than 120 writes by this user in 10 minutes among registering a request, registering or updating a quote, marking, and unmarking (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(procurement): ProcurementState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterPurchaseRequestBody>,
) -> Result<(StatusCode, Json<PurchaseRequestBody>), UseCaseError> {
    let response = RegisterPurchaseRequestUseCase::new(
        procurement.repositories.clone(),
        procurement.ports.clone(),
    )
    .handle(
        &actor,
        RegisterPurchaseRequestRequest {
            task_id: body.task_id,
            requested_on: body.requested_on,
            item: body.item,
            product_id: body.product_id,
            quantity: body.quantity,
            unit: body.unit,
            requested_by: body.requested_by,
            notes: body.notes,
            quote: body.quote.map(|quote| FirstQuote {
                store_name: quote.store_name,
                product_unit_price: quote.product_unit_price,
                service_unit_price: quote.service_unit_price,
                details: QuoteDetails {
                    link: quote.link,
                    model: quote.model,
                    quantity: quote.quantity,
                    freight: quote.freight,
                    notes: quote.notes,
                },
            }),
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
        Json(PurchaseRequestBody::new(&response.data, &response.labels)),
    ))
}

#[utoipa::path(
    get,
    path = "/purchase-requests",
    operation_id = "procurement_purchase_request_list",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(PurchaseRequestListQuery),
    responses(
        (status = 200, description = "The company's requests, the newest number first (`year`, then `sequence`, both descending). `status` takes one or more statuses separated by commas; `pending_expense=true` keeps the bought requests without an expense recorded (\"Falta lançar\"); `from` and `to` are dates on `requested_on`, both included; `requested_by` is the exact name; `task_id` keeps the requests of that task, in the order of their numbers (`year`, then `sequence`, both ascending), each with its `quotes` too, and is empty for a task the company doesn't have; `search` finds the requests whose item contains the term, compared without case or accents, or whose number is the term (`12/2026` or `012/2026`). Each item is the request as in `procurement_purchase_request_get` without `quotes` unless `task_id` comes, with `quotes_count` (`null`, as the prices, for a caller without `quote:read`; with `task_id`, the task's responsible sees them too)", body = PurchaseRequestListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `purchase_request:read`: any list but the one of a task he is responsible for, or a `task_id` that doesn't exist (`forbidden`)", body = ErrorBody),
        (status = 422, description = "An invalid page or status (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PurchaseRequestListQuery>,
) -> Result<Json<PurchaseRequestListBody>, UseCaseError> {
    let response = ListPurchaseRequestsUseCase::new(
        procurement.repositories.clone(),
        procurement.ports.clone(),
    )
    .handle(
        &actor,
        ListPurchaseRequestsRequest {
            task_id: query.task_id,
            page: query.page,
            per_page: query.per_page,
            statuses: query
                .status
                .as_deref()
                .map(|statuses| {
                    statuses
                        .split(',')
                        .map(str::trim)
                        .filter(|status| !status.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            pending_expense: query.pending_expense,
            from: query.from,
            to: query.to,
            requested_by: query.requested_by,
            product_id: query.product_id,
            search: query.search,
        },
    )
    .await?;
    Ok(Json(PurchaseRequestListBody {
        data: response
            .data
            .iter()
            .map(|request| {
                PurchaseRequestListItemData::new(request, &response.labels, query.task_id.is_some())
            })
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/purchase-requests/person-names",
    operation_id = "procurement_purchase_request_person_names",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(NamesQuery),
    responses(
        (status = 200, description = "The distinct names typed as who asked and who bought in the company's requests that contain `search`, compared without case or accents, at most 20, in alphabetical order", body = NamesBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase_request:read` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn person_names(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiQuery(query): ApiQuery<NamesQuery>,
) -> Result<Json<NamesBody>, UseCaseError> {
    let response = PersonNamesUseCase::new(procurement.repositories.clone())
        .handle(
            &actor,
            PersonNamesRequest {
                search: query.search,
            },
        )
        .await?;
    Ok(Json(NamesBody {
        data: response.data,
    }))
}

#[utoipa::path(
    get,
    path = "/purchase-requests/{id}",
    operation_id = "procurement_purchase_request_get",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The request's id")),
    responses(
        (status = 200, description = REQUEST, body = PurchaseRequestBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `purchase_request:read`: a request that isn't of a task he is responsible for, or that doesn't exist (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PurchaseRequestBody>, UseCaseError> {
    let response =
        GetPurchaseRequestUseCase::new(procurement.repositories.clone(), procurement.ports.clone())
            .handle(&actor, GetPurchaseRequestRequest { id })
            .await?;
    Ok(Json(PurchaseRequestBody::new(
        &response.data,
        &response.labels,
    )))
}

#[utoipa::path(
    patch,
    path = "/purchase-requests/{id}",
    operation_id = "procurement_purchase_request_update",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The request's id")),
    request_body(
        content = UpdatePurchaseRequestBody,
        description = "Only the fields that change; `null` clears `product_id` and `notes`. A change of `quantity` that changes the marked quote's total takes the mark off. `requested_on`, `requested_by`, and `notes` change in any status but `canceled`; `item`, `product_id`, `quantity`, and `unit` only in `waiting`, `quoting`, or `rejected`; `bought_on` and `bought_by` only in `bought`. `version` is the request's version the client read. An update that changes nothing writes nothing"
    ),
    responses(
        (status = 200, description = "The whole request, as in `procurement_purchase_request_get`", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase_request:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request or product in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The store is chosen (`purchase_request_choice_made`), it was bought (`purchase_request_bought`), it is canceled (`purchase_request_canceled`), it isn't bought (`purchase_request_not_bought`), a grain product (`product_is_grain`), or invalid data (`invalid`, with `field`; on `quantity` also when a quote's total would round to R$ 0,00 or not fit in cents)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdatePurchaseRequestBody>,
) -> Result<Json<PurchaseRequestBody>, UseCaseError> {
    let response = UpdatePurchaseRequestUseCase::new(
        procurement.repositories.clone(),
        procurement.ports.clone(),
    )
    .handle(
        &actor,
        UpdatePurchaseRequestRequest {
            id,
            version: body.version,
            requested_on: body.requested_on,
            item: body.item,
            product_id: body.product_id,
            quantity: body.quantity,
            unit: body.unit,
            requested_by: body.requested_by,
            notes: body.notes,
            bought_on: body.bought_on,
            bought_by: body.bought_by,
        },
    )
    .await?;
    Ok(Json(PurchaseRequestBody::new(
        &response.data,
        &response.labels,
    )))
}

#[utoipa::path(
    post,
    path = "/purchase-requests/{id}/mark",
    operation_id = "procurement_purchase_request_mark",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The request's id")),
    request_body(content = MarkBody, description = "Marks one of the request's quotes as \"Escolhida\" (`quote_id`), with an optional `reason`: buying above the lowest total still requires one. It changes no status and locks nothing; the last mark wins. The same quote with the same reason writes nothing"),
    responses(
        (status = 200, description = "The whole request, with `mark`, as in `procurement_purchase_request_get`", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `quote:update`: a request that isn't of a task he is responsible for, or that doesn't exist (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company, or no such quote in it (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The store is chosen (`purchase_request_choice_made`), it was bought (`purchase_request_bought`), it is canceled (`purchase_request_canceled`), or an invalid reason (`invalid`, with `field`)", body = ErrorBody),
        (status = 429, description = "More than 120 writes by this user in 10 minutes among registering a request, registering or updating a quote, marking, and unmarking (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn mark(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<MarkBody>,
) -> Result<Json<PurchaseRequestBody>, UseCaseError> {
    let response =
        MarkQuoteUseCase::new(procurement.repositories.clone(), procurement.ports.clone())
            .handle(
                &actor,
                MarkQuoteRequest {
                    id,
                    version: body.version,
                    quote_id: body.quote_id,
                    reason: body.reason,
                },
            )
            .await?;
    Ok(Json(PurchaseRequestBody::new(
        &response.data,
        &response.labels,
    )))
}

#[utoipa::path(
    post,
    path = "/purchase-requests/{id}/unmark",
    operation_id = "procurement_purchase_request_unmark",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The request's id")),
    request_body(content = Option<VersionBody>, description = "Optional: the request's `version` the client read. Takes the mark off; without a mark it writes nothing"),
    responses(
        (status = 200, description = "The whole request, with `mark` `null`, as in `procurement_purchase_request_get`", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `quote:update`: a request that isn't of a task he is responsible for, or that doesn't exist (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The store is chosen (`purchase_request_choice_made`), it was bought (`purchase_request_bought`), or it is canceled (`purchase_request_canceled`)", body = ErrorBody),
        (status = 429, description = "More than 120 writes by this user in 10 minutes among registering a request, registering or updating a quote, marking, and unmarking (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn unmark(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<VersionBody>>,
) -> Result<Json<PurchaseRequestBody>, UseCaseError> {
    let body = body.map(|ApiJson(body)| body).unwrap_or_default();
    let response =
        UnmarkQuoteUseCase::new(procurement.repositories.clone(), procurement.ports.clone())
            .handle(
                &actor,
                UnmarkQuoteRequest {
                    id,
                    version: body.version,
                },
            )
            .await?;
    Ok(Json(PurchaseRequestBody::new(
        &response.data,
        &response.labels,
    )))
}

#[utoipa::path(
    post,
    path = "/purchase-requests/{id}/choose",
    operation_id = "procurement_purchase_request_choose",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The request's id")),
    request_body(
        content = ChooseBody,
        description = "With quotes, `quote_id` (one of the request's); without quotes, the `store_name` and the `amount` typed, in cents. `reason` is required when the chosen quote's total is above the lowest. Only while the company requires approval; the owners and the members with `purchase_approval:create`, except whoever chose, are told (`PurchaseApprovalRequested`). `version` (the request's version the client read) is required when the request has a task"
    ),
    responses(
        (status = 200, description = "The request, `Aguardando aprovação` (`awaiting_approval`), as in `procurement_purchase_request_get`", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `quote:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company, or a `quote_id` that isn't one of its quotes (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The company doesn't require approval, or not for a purchase of this value (`approval_not_required`), the store is already chosen (`purchase_request_choice_made`), it was bought (`purchase_request_bought`), it is canceled (`purchase_request_canceled`), or invalid data (`invalid`, with `field`: `quote_id` for a store typed on a request with quotes, `store_name`, `amount`, `reason`, or `version` missing on a request with a task)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn choose(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ChooseBody>,
) -> Result<Json<PurchaseRequestBody>, UseCaseError> {
    let response = ChoosePurchaseRequestUseCase::new(
        procurement.repositories.clone(),
        procurement.ports.clone(),
    )
    .handle(
        &actor,
        ChoosePurchaseRequestRequest {
            id,
            version: body.version,
            quote_id: body.quote_id,
            store_name: body.store_name,
            amount: body.amount,
            reason: body.reason,
        },
    )
    .await?;
    Ok(Json(PurchaseRequestBody::new(
        &response.data,
        &response.labels,
    )))
}

#[utoipa::path(
    post,
    path = "/purchase-requests/{id}/undo-choice",
    operation_id = "procurement_purchase_request_undo_choice",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The request's id")),
    request_body(content = Option<VersionBody>, description = "Optional: the request's `version` the client read"),
    responses(
        (status = 200, description = "The request without its choice nor its approval, `Em cotação` (`quoting`), or `Aguardando` (`waiting`) without quotes", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `quote:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "No store is chosen (`purchase_request_no_choice`), it was bought (`purchase_request_bought`), or it is canceled (`purchase_request_canceled`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn undo_choice(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<VersionBody>>,
) -> Result<Json<PurchaseRequestBody>, UseCaseError> {
    let body = body.map(|ApiJson(body)| body).unwrap_or_default();
    let response =
        UndoChoiceUseCase::new(procurement.repositories.clone(), procurement.ports.clone())
            .handle(
                &actor,
                UndoChoiceRequest {
                    id,
                    version: body.version,
                },
            )
            .await?;
    Ok(Json(PurchaseRequestBody::new(
        &response.data,
        &response.labels,
    )))
}

#[utoipa::path(
    post,
    path = "/purchase-requests/{id}/approve",
    operation_id = "procurement_purchase_request_approve",
    tag = "procurement",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The request's id")),
    request_body(content = Option<DecisionBody>, description = "Optional: a `note` and the request's `version` the client read. Whoever chose is told (`PurchaseApprovalDecided`) unless he is the one deciding"),
    responses(
        (status = 200, description = "The request, `Aprovado` (`approved`), with its `approval`", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase_approval:create`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The request isn't awaiting approval (`purchase_request_not_awaiting_approval`), it is canceled (`purchase_request_canceled`), or an invalid note (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn approve(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<DecisionBody>>,
) -> Result<Json<PurchaseRequestBody>, UseCaseError> {
    let body = body.map(|ApiJson(body)| body).unwrap_or_default();
    let response = ApprovePurchaseRequestUseCase::new(
        procurement.repositories.clone(),
        procurement.ports.clone(),
    )
    .handle(
        &actor,
        ApprovePurchaseRequestRequest {
            id,
            version: body.version,
            note: body.note,
        },
    )
    .await?;
    Ok(Json(PurchaseRequestBody::new(
        &response.data,
        &response.labels,
    )))
}

#[utoipa::path(
    post,
    path = "/purchase-requests/{id}/reject",
    operation_id = "procurement_purchase_request_reject",
    tag = "procurement",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The request's id")),
    request_body(content = Option<DecisionBody>, description = "Optional: a `note` and the request's `version` the client read. Whoever chose is told (`PurchaseApprovalDecided`) unless he is the one deciding"),
    responses(
        (status = 200, description = "The request, `Não aprovado` (`rejected`), without its choice, with the decision in `approval` (the store and value refused) until a new choice", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase_approval:create`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The request isn't awaiting approval (`purchase_request_not_awaiting_approval`), it is canceled (`purchase_request_canceled`), or an invalid note (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reject(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<DecisionBody>>,
) -> Result<Json<PurchaseRequestBody>, UseCaseError> {
    let body = body.map(|ApiJson(body)| body).unwrap_or_default();
    let response = RejectPurchaseRequestUseCase::new(
        procurement.repositories.clone(),
        procurement.ports.clone(),
    )
    .handle(
        &actor,
        RejectPurchaseRequestRequest {
            id,
            version: body.version,
            note: body.note,
        },
    )
    .await?;
    Ok(Json(PurchaseRequestBody::new(
        &response.data,
        &response.labels,
    )))
}

#[utoipa::path(
    post,
    path = "/purchase-requests/{id}/buy",
    operation_id = "procurement_purchase_request_buy",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The request's id")),
    request_body(
        content = BuyBody,
        description = "From `waiting`, `quoting`, or `rejected` while the company doesn't require approval for a purchase of this value: the store as in `procurement_purchase_request_choose` (`quote_id`, or `store_name` and `amount` without quotes) and `reason`. From `approved`: no store, it buys the approved choice. Always `bought_by` (who bought, typed) and `bought_on` (defaults to today in Brasília time, never in the future). `version` (the request's version the client read) is required when the request has a task"
    ),
    responses(
        (status = 200, description = "The request, `Comprado` (`bought`), with `pending_expense` true until its expense is recorded in finance", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `quote:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company, or a `quote_id` that isn't one of its quotes (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The company requires approval for a purchase of this value (`approval_required`), the request awaits approval (`purchase_request_awaiting_approval`), another store or value than the approved one (`choice_not_approved`), it was bought (`purchase_request_bought`), it is canceled (`purchase_request_canceled`), or invalid data (`invalid`, with `field`: `quote_id`, `store_name`, `amount`, `reason`, `bought_on`, `bought_by`, or `version` missing on a request with a task)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn buy(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<BuyBody>,
) -> Result<Json<PurchaseRequestBody>, UseCaseError> {
    let response =
        BuyPurchaseRequestUseCase::new(procurement.repositories.clone(), procurement.ports.clone())
            .handle(
                &actor,
                BuyPurchaseRequestRequest {
                    id,
                    version: body.version,
                    quote_id: body.quote_id,
                    store_name: body.store_name,
                    amount: body.amount,
                    reason: body.reason,
                    bought_on: body.bought_on,
                    bought_by: body.bought_by,
                },
            )
            .await?;
    Ok(Json(PurchaseRequestBody::new(
        &response.data,
        &response.labels,
    )))
}

#[utoipa::path(
    post,
    path = "/purchase-requests/{id}/undo-buy",
    operation_id = "procurement_purchase_request_undo_buy",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The request's id")),
    request_body(content = Option<VersionBody>, description = "Optional: the request's `version` the client read"),
    responses(
        (status = 200, description = "The request back to `approved` when it was approved; otherwise without its choice, `quoting`, or `waiting` without quotes", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `quote:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Its expense is recorded (`purchase_request_has_expense`), it isn't bought (`purchase_request_not_bought`), or it is canceled (`purchase_request_canceled`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn undo_buy(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<VersionBody>>,
) -> Result<Json<PurchaseRequestBody>, UseCaseError> {
    let body = body.map(|ApiJson(body)| body).unwrap_or_default();
    let response = UndoBuyUseCase::new(procurement.repositories.clone(), procurement.ports.clone())
        .handle(
            &actor,
            UndoBuyRequest {
                id,
                version: body.version,
            },
        )
        .await?;
    Ok(Json(PurchaseRequestBody::new(
        &response.data,
        &response.labels,
    )))
}

#[utoipa::path(
    post,
    path = "/purchase-requests/{id}/cancel",
    operation_id = "procurement_purchase_request_cancel",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The request's id")),
    request_body(content = CancelBody, description = "The `reason` (required) and the request's `version` the client read. A request is never removed: it is canceled, and keeps its quotes, choice, and approval"),
    responses(
        (status = 200, description = "The request, `Cancelado` (`canceled`), with its `cancellation`", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase_request:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "It was bought (`purchase_request_bought`), it is already canceled (`purchase_request_canceled`), or no reason (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn cancel(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<CancelBody>,
) -> Result<Json<PurchaseRequestBody>, UseCaseError> {
    let response = CancelPurchaseRequestUseCase::new(
        procurement.repositories.clone(),
        procurement.ports.clone(),
    )
    .handle(
        &actor,
        CancelPurchaseRequestRequest {
            id,
            version: body.version,
            reason: body.reason,
        },
    )
    .await?;
    Ok(Json(PurchaseRequestBody::new(
        &response.data,
        &response.labels,
    )))
}
