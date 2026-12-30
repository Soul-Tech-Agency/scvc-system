use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use rust_decimal::Decimal;
use serde::Deserialize;
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{NamesBody, ProcurementState, PurchaseRequestBody, present};
use super::purchase_request::NamesQuery;
use crate::application::usecases::quote::register::{RegisterQuoteRequest, RegisterQuoteUseCase};
use crate::application::usecases::quote::remove::{RemoveQuoteRequest, RemoveQuoteUseCase};
use crate::application::usecases::quote::store_names::{StoreNamesRequest, StoreNamesUseCase};
use crate::application::usecases::quote::update::{UpdateQuoteRequest, UpdateQuoteUseCase};
use crate::enterprise::entities::quote::QuoteDetails;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterQuoteBody {
    #[schema(example = 3)]
    version: Option<i64>,
    #[schema(example = "Casa do Construtor")]
    store_name: Option<String>,
    #[schema(example = 3_800)]
    product_unit_price: i64,
    #[schema(example = 500)]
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
#[serde(deny_unknown_fields)]
pub struct UpdateQuoteBody {
    #[schema(example = 3)]
    version: Option<i64>,
    store_name: Option<String>,
    #[schema(example = 3_700)]
    product_unit_price: Option<i64>,
    service_unit_price: Option<i64>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    link: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    model: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, example = "2")]
    quantity: Option<Option<Decimal>>,
    #[schema(example = 8_000)]
    freight: Option<i64>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    notes: Option<Option<String>>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct VersionQuery {
    #[param(example = 3)]
    version: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct QuotePath {
    id: Uuid,
    quote_id: Uuid,
}

#[utoipa::path(
    post,
    path = "/purchase-requests/{id}/quotes",
    operation_id = "procurement_quote_register",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The request's id"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per quote, sent again with every retry of the same request. For 7 days, the same key and body answer the quote the first request saved, and save nothing"),
    ),
    request_body(
        content = RegisterQuoteBody,
        description = "One store's prices for the request, in cents per unit of the request: `product_unit_price` and `service_unit_price` (the labor), both 0 or more and not both 0. Optional: `link` (an `http` or `https` address without user or password, stored normalized, up to 2,000 characters), `model` (up to 200 characters), `quantity` (a decimal string above 0 with up to 3 places; without it, the request's), `freight` (cents for the whole quote, 0 when absent), and `notes` (up to 10,000 characters, line breaks allowed). Any number of stores; the first quote moves `waiting` to `quoting`"
    ),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the whole request as it is now, with the quote the first request saved; nothing is saved", body = PurchaseRequestBody),
        (status = 201, description = "The whole request with the new quote, as in `procurement_purchase_request_get`", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `quote:create`: a request that isn't of a task he is responsible for, or that doesn't exist (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The store is chosen (`purchase_request_choice_made`), it was bought (`purchase_request_bought`), it is canceled (`purchase_request_canceled`), or invalid data (`invalid`, with `field`: no store, a negative price or one of R$ 100.000.000,00 or more, or on `product_unit_price` both prices at 0 or a total that rounds to R$ 0,00 or doesn't fit in cents, a `link` that isn't a web address, a `quantity` of 0 or less, a negative `freight` or one of R$ 100.000.000,00 or more, or a text too long), or `request_quote_limit` when the caller acts only as the task's responsible and the request already has 30 quotes; the `Idempotency-Key` was already used in another request, or in one the caller can't read (`idempotency_key_reused`); its quote was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 429, description = "More than 120 writes by this user in 10 minutes among registering a request, registering or updating a quote, marking, and unmarking (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<RegisterQuoteBody>,
) -> Result<(StatusCode, Json<PurchaseRequestBody>), UseCaseError> {
    let response =
        RegisterQuoteUseCase::new(procurement.repositories.clone(), procurement.ports.clone())
            .handle(
                &actor,
                RegisterQuoteRequest {
                    request_id: id,
                    version: body.version,
                    store_name: body.store_name,
                    product_unit_price: body.product_unit_price,
                    service_unit_price: body.service_unit_price,
                    details: QuoteDetails {
                        link: body.link,
                        model: body.model,
                        quantity: body.quantity,
                        freight: body.freight,
                        notes: body.notes,
                    },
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
    patch,
    path = "/purchase-requests/{id}/quotes/{quote_id}",
    operation_id = "procurement_quote_update",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The request's id"),
        ("quote_id" = Uuid, Path, description = "The quote's id"),
    ),
    request_body(content = UpdateQuoteBody, description = "Only the fields that change, while no store is chosen (`quoting` or `rejected`); `null` clears `link`, `model`, `quantity`, and `notes`; `freight` takes 0. When the quote is the marked one and its store or total changes, the mark falls (`mark` comes `null`)"),
    responses(
        (status = 200, description = "The whole request, as in `procurement_purchase_request_get`", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `quote:update`: a request that isn't of a task he is responsible for, or that doesn't exist (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company, or no such quote in it (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The store is chosen (`purchase_request_choice_made`), it was bought (`purchase_request_bought`), it is canceled (`purchase_request_canceled`), or invalid data (`invalid`, with `field`: as in `procurement_quote_register`)", body = ErrorBody),
        (status = 429, description = "More than 120 writes by this user in 10 minutes among registering a request, registering or updating a quote, marking, and unmarking (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(path): ApiPath<QuotePath>,
    ApiJson(body): ApiJson<UpdateQuoteBody>,
) -> Result<Json<PurchaseRequestBody>, UseCaseError> {
    let response =
        UpdateQuoteUseCase::new(procurement.repositories.clone(), procurement.ports.clone())
            .handle(
                &actor,
                UpdateQuoteRequest {
                    request_id: path.id,
                    quote_id: path.quote_id,
                    version: body.version,
                    store_name: body.store_name,
                    product_unit_price: body.product_unit_price,
                    service_unit_price: body.service_unit_price,
                    link: body.link,
                    model: body.model,
                    quantity: body.quantity,
                    freight: body.freight,
                    notes: body.notes,
                },
            )
            .await?;
    Ok(Json(PurchaseRequestBody::new(
        &response.data,
        &response.labels,
    )))
}

#[utoipa::path(
    delete,
    path = "/purchase-requests/{id}/quotes/{quote_id}",
    operation_id = "procurement_quote_remove",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The request's id"),
        ("quote_id" = Uuid, Path, description = "The quote's id"),
        VersionQuery,
    ),
    responses(
        (status = 200, description = "The whole request without the quote; removing the last quote of a `quoting` request moves it back to `waiting`, and removing the marked one takes the mark off. The quote is deleted with its files, and its audit record keeps it and what its files were", body = PurchaseRequestBody),
        (status = 400, description = "Malformed id or query (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `quote:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company, or no such quote in it (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The store is chosen (`purchase_request_choice_made`), it was bought (`purchase_request_bought`), or it is canceled (`purchase_request_canceled`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(path): ApiPath<QuotePath>,
    ApiQuery(query): ApiQuery<VersionQuery>,
) -> Result<Json<PurchaseRequestBody>, UseCaseError> {
    let response = RemoveQuoteUseCase::new(
        procurement.repositories.clone(),
        procurement.ports.clone(),
        procurement.file_storage.clone(),
    )
    .handle(
        &actor,
        RemoveQuoteRequest {
            request_id: path.id,
            quote_id: path.quote_id,
            version: query.version,
        },
    )
    .await?;
    Ok(Json(PurchaseRequestBody::new(
        &response.data,
        &response.labels,
    )))
}

#[utoipa::path(
    get,
    path = "/purchase-requests/store-names",
    operation_id = "procurement_quote_store_names",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    params(NamesQuery),
    responses(
        (status = 200, description = "The distinct store names of the company's quotes and of its purchases without a quote that contain `search`, compared without case or accents, at most 20, in alphabetical order", body = NamesBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `quote:read` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn store_names(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiQuery(query): ApiQuery<NamesQuery>,
) -> Result<Json<NamesBody>, UseCaseError> {
    let response = StoreNamesUseCase::new(procurement.repositories.clone())
        .handle(
            &actor,
            StoreNamesRequest {
                search: query.search,
            },
        )
        .await?;
    Ok(Json(NamesBody {
        data: response.data,
    }))
}
