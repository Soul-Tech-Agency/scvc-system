use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, TitleSummaryData, present};
use crate::application::usecases::Labels;
use crate::application::usecases::freight::PaymentInput;
use crate::application::usecases::freight::get::{GetFreightRequest, GetFreightUseCase};
use crate::application::usecases::freight::list::{ListFreightsRequest, ListFreightsUseCase};
use crate::application::usecases::freight::register::{
    RegisterFreightRequest, RegisterFreightUseCase,
};
use crate::application::usecases::freight::remove::{RemoveFreightRequest, RemoveFreightUseCase};
use crate::application::usecases::freight::update::{UpdateFreightRequest, UpdateFreightUseCase};
use crate::enterprise::entities::freight::Freight;

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct FreightPaymentBody {
    #[schema(example = "per_km")]
    method: String,
    #[schema(example = 350)]
    rate: i64,
    #[schema(value_type = Option<String>, example = "120.5")]
    measure: Option<Decimal>,
    #[schema(example = "2026-04-10")]
    due_on: NaiveDate,
}

impl FreightPaymentBody {
    fn input(self) -> PaymentInput {
        PaymentInput {
            method: self.method,
            rate: self.rate,
            measure: self.measure,
            due_on: self.due_on,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterFreightBody {
    ticket_id: Option<Uuid>,
    carrier_id: Option<Uuid>,
    #[schema(example = "cif")]
    terms: String,
    company_pays: Option<bool>,
    payment: Option<FreightPaymentBody>,
    #[schema(example = 90_000)]
    informed_value: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateFreightBody {
    carrier_id: Option<Uuid>,
    terms: Option<String>,
    company_pays: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<FreightPaymentBody>)]
    payment: Option<Option<FreightPaymentBody>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i64>)]
    informed_value: Option<Option<i64>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FreightPaymentData {
    #[schema(example = "per_km")]
    method: String,
    rate: i64,
    #[schema(required = true, example = "120.5")]
    measure: Option<String>,
    value: i64,
    due_on: NaiveDate,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FreightData {
    id: Uuid,
    #[schema(required = true)]
    ticket_id: Option<Uuid>,
    #[schema(required = true, example = "000123")]
    ticket_scale_code: Option<String>,
    carrier_id: Uuid,
    #[schema(required = true, example = "Transportes Rápidos")]
    carrier_name: Option<String>,
    #[schema(example = "cif")]
    terms: String,
    company_pays: bool,
    #[schema(required = true)]
    payment: Option<FreightPaymentData>,
    #[schema(required = true)]
    informed_value: Option<i64>,
    #[serde(flatten)]
    title: TitleSummaryData,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl FreightData {
    fn new(freight: &Freight, labels: &Labels) -> Self {
        Self {
            id: freight.id(),
            ticket_id: freight.ticket_id(),
            ticket_scale_code: freight
                .ticket_id()
                .and_then(|id| labels.ticket(id))
                .map(str::to_string),
            carrier_id: freight.carrier_id(),
            carrier_name: labels.partner(freight.carrier_id()).map(str::to_string),
            terms: freight.terms().as_str().to_string(),
            company_pays: freight.company_pays(),
            payment: freight.payment().map(|payment| FreightPaymentData {
                method: payment.method().as_str().to_string(),
                rate: payment.rate(),
                measure: payment.measure().map(|measure| measure.to_string()),
                value: payment.value(),
                due_on: payment.due_on(),
            }),
            informed_value: freight.informed_value(),
            title: TitleSummaryData::from_labels(labels, freight.id()),
            created_at: freight.created_at(),
            deleted_at: freight.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FreightBody {
    data: FreightData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FreightListBody {
    data: Vec<FreightData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FreightListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    ticket_id: Option<Uuid>,
    carrier_id: Option<Uuid>,
    company_pays: Option<bool>,
    #[param(example = "2026-03-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    to: Option<NaiveDate>,
}

#[utoipa::path(
    post,
    path = "/freights",
    operation_id = "finance_freight_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per freight, sent again with every retry of the same request. For 7 days, the same key and body answer the freight the first request saved, and save nothing")),
    request_body(
        content = RegisterFreightBody,
        description = "The freight of a trip. With a ticket, who pays comes from it (an outbound ticket with `cif` or an inbound one with `fob`) and the carrier defaults to the ticket's; without one, `company_pays` and `carrier_id` are required. `payment` only when the company pays: `measure` is the km or the hours, a decimal string with up to 3 places (for `per_ton`, the ticket's net weight in tons when absent; none for `fixed`); `informed_value` only when it doesn't"
    ),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the freight the first request saved, as it is now, with the payable's fields `null` for a caller without `freight:read`; nothing is saved", body = FreightBody),
        (status = 201, description = "The freight; when the company pays, its payable to the carrier is generated", body = FreightBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `freight:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The ticket or the carrier doesn't exist in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`), such as a payment when the company doesn't pay; the `Idempotency-Key` already saved a freight with another body, or one corrected since for a caller without `freight:read` (`idempotency_key_reused`), or that freight was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterFreightBody>,
) -> Result<(StatusCode, Json<FreightBody>), UseCaseError> {
    let response = RegisterFreightUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            RegisterFreightRequest {
                retry,
                ticket_id: body.ticket_id,
                carrier_id: body.carrier_id,
                terms: body.terms,
                company_pays: body.company_pays,
                payment: body.payment.map(FreightPaymentBody::input),
                informed_value: body.informed_value,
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
        Json(FreightBody {
            data: FreightData::new(&response.data, &response.labels),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/freights",
    operation_id = "finance_freight_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(FreightListQuery),
    responses(
        (status = 200, description = "The company's freights not removed, latest registered first; `from` and `to` are dates on the registration, in Brasília time", body = FreightListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `freight:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<FreightListQuery>,
) -> Result<Json<FreightListBody>, UseCaseError> {
    let response = ListFreightsUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListFreightsRequest {
                page: query.page,
                per_page: query.per_page,
                ticket_id: query.ticket_id,
                carrier_id: query.carrier_id,
                company_pays: query.company_pays,
                from: query.from,
                to: query.to,
            },
        )
        .await?;
    Ok(Json(FreightListBody {
        data: response
            .data
            .iter()
            .map(|freight| FreightData::new(freight, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/freights/{id}",
    operation_id = "finance_freight_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The freight's id")),
    responses(
        (status = 200, description = "The freight, with its payable", body = FreightBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `freight:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such freight in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<FreightBody>, UseCaseError> {
    let response = GetFreightUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetFreightRequest { id })
        .await?;
    Ok(Json(FreightBody {
        data: FreightData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    patch,
    path = "/freights/{id}",
    operation_id = "finance_freight_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The freight's id")),
    request_body(
        content = UpdateFreightBody,
        description = "Only the fields that change, any but the ticket; `null` clears `payment` or `informed_value`. Who pays doesn't change after registering; when the company pays, the value is recalculated and the payable updated, only while it has no settlement"
    ),
    responses(
        (status = 200, description = "The freight with the changes", body = FreightBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `freight:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such freight, ticket, or carrier in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It, or its payable, changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Who pays would change (`freight_payer_fixed`), it is in the cost of an input purchase (`freight_of_input_purchase`), its payable has settlements (`title_has_settlements`, with \"Estorne o Não cobrado antes.\" when a live Não cobrado blocks it), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateFreightBody>,
) -> Result<Json<FreightBody>, UseCaseError> {
    let response = UpdateFreightUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            UpdateFreightRequest {
                id,
                carrier_id: body.carrier_id,
                terms: body.terms,
                company_pays: body.company_pays,
                payment: body
                    .payment
                    .map(|payment| payment.map(FreightPaymentBody::input)),
                informed_value: body.informed_value,
            },
        )
        .await?;
    Ok(Json(FreightBody {
        data: FreightData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    delete,
    path = "/freights/{id}",
    operation_id = "finance_freight_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The freight's id")),
    responses(
        (status = 200, description = "The freight, removed with its payable; the names are null", body = FreightBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `freight:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such freight in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "It, or its payable, changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "It is in the cost of an input purchase (`freight_of_input_purchase`), or its payable has settlements (`title_has_settlements`, with \"Estorne o Não cobrado antes.\" when a live Não cobrado blocks it)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<FreightBody>, UseCaseError> {
    let response = RemoveFreightUseCase::new(finance.repositories.clone())
        .handle(&actor, RemoveFreightRequest { id })
        .await?;
    Ok(Json(FreightBody {
        data: FreightData::new(&response.data, &Labels::default()),
    }))
}
