use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Deserialize;
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{NamesBody, ProcurementState, PurchaseRequestBody};
use super::purchase_request::NamesQuery;
use crate::application::usecases::quote::register::{RegisterQuoteRequest, RegisterQuoteUseCase};
use crate::application::usecases::quote::remove::{RemoveQuoteRequest, RemoveQuoteUseCase};
use crate::application::usecases::quote::store_names::{StoreNamesRequest, StoreNamesUseCase};
use crate::application::usecases::quote::update::{UpdateQuoteRequest, UpdateQuoteUseCase};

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
    params(("id" = Uuid, Path, description = "The request's id")),
    request_body(
        content = RegisterQuoteBody,
        description = "One store's prices for the request, in cents per unit of the request: `product_unit_price` and `service_unit_price` (the labor), both 0 or more and not both 0. Any number of stores; the first quote moves `waiting` to `quoting`"
    ),
    responses(
        (status = 201, description = "The whole request with the new quote, as in `procurement_purchase_request_get`", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `quote:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The store is chosen (`purchase_request_choice_made`), it was bought (`purchase_request_bought`), it is canceled (`purchase_request_canceled`), or invalid data (`invalid`, with `field`: no store, a negative price or one of R$ 100.000.000,00 or more, or on `product_unit_price` both prices at 0 or a total that rounds to R$ 0,00 or doesn't fit in cents)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RegisterQuoteBody>,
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
                },
            )
            .await?;
    Ok((
        StatusCode::CREATED,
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
    request_body(content = UpdateQuoteBody, description = "Only the fields that change, while no store is chosen (`quoting` or `rejected`)"),
    responses(
        (status = 200, description = "The whole request, as in `procurement_purchase_request_get`", body = PurchaseRequestBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `quote:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request in the company, or no such quote in it (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request changed since `version` was read, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The store is chosen (`purchase_request_choice_made`), it was bought (`purchase_request_bought`), it is canceled (`purchase_request_canceled`), or invalid data (`invalid`, with `field`: as in `procurement_quote_register`)", body = ErrorBody),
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
        (status = 200, description = "The whole request without the quote; removing the last quote of a `quoting` request moves it back to `waiting`. The quote is deleted, and its audit record keeps it", body = PurchaseRequestBody),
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
    let response =
        RemoveQuoteUseCase::new(procurement.repositories.clone(), procurement.ports.clone())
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
