use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{State as FinanceState, nullable, schemas};
use crate::application::usecases::freight::get::GetFreightRequest;
use crate::application::usecases::freight::list::ListFreightsRequest;
use crate::application::usecases::freight::register::RegisterFreightRequest;
use crate::application::usecases::freight::remove::RemoveFreightRequest;
use crate::application::usecases::freight::update::UpdateFreightRequest;
use crate::application::usecases::freight::{FreightChanges, FreightFields, PaymentFields};
use crate::enterprise::entities::Freight;

#[derive(Deserialize, ToSchema)]
pub(crate) struct FreightPaymentBody {
    #[schema(value_type = schemas::FreightMethod, example = "per_ton")]
    method: String,
    rate: i64,
    #[schema(value_type = Option<String>, example = "33.015")]
    measure: Option<Decimal>,
    due_on: NaiveDate,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct FreightBody {
    carrier_id: Option<Uuid>,
    #[schema(value_type = schemas::FreightTerms, example = "cif")]
    terms: String,
    company_pays: Option<bool>,
    payment: Option<FreightPaymentBody>,
    informed_value: Option<i64>,
}

impl From<FreightPaymentBody> for PaymentFields {
    fn from(body: FreightPaymentBody) -> Self {
        Self {
            method: body.method,
            rate: body.rate,
            measure: body.measure,
            due_on: body.due_on,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateFreightBody {
    #[schema(nullable = false)]
    carrier_id: Option<Uuid>,
    #[schema(value_type = Option<schemas::FreightTerms>, example = "cif", nullable = false)]
    terms: Option<String>,
    #[schema(nullable = false)]
    company_pays: Option<bool>,
    #[serde(default, deserialize_with = "nullable")]
    #[schema(nullable)]
    payment: Option<Option<FreightPaymentBody>>,
    #[serde(default, deserialize_with = "nullable")]
    #[schema(nullable)]
    informed_value: Option<Option<i64>>,
}

impl From<UpdateFreightBody> for FreightChanges {
    fn from(body: UpdateFreightBody) -> Self {
        Self {
            carrier_id: body.carrier_id,
            terms: body.terms,
            company_pays: body.company_pays,
            payment: body.payment.map(|p| p.map(Into::into)),
            informed_value: body.informed_value,
        }
    }
}

impl From<FreightBody> for FreightFields {
    fn from(body: FreightBody) -> Self {
        Self {
            carrier_id: body.carrier_id,
            terms: body.terms,
            company_pays: body.company_pays,
            payment: body.payment.map(Into::into),
            informed_value: body.informed_value,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterFreightBody {
    ticket_id: Option<Uuid>,
    #[serde(flatten)]
    fields: FreightBody,
}

#[cfg(test)]
impl RegisterFreightBody {
    pub(crate) fn into_fields(self) -> FreightFields {
        self.fields.into()
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListFreightsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    ticket_id: Option<Uuid>,
    carrier_id: Option<Uuid>,
    company_pays: Option<bool>,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct FreightPaymentData {
    #[schema(value_type = schemas::FreightMethod)]
    method: String,
    rate: i64,
    #[schema(value_type = Option<String>, example = "33.015")]
    measure: Option<Decimal>,
    value: i64,
    due_on: NaiveDate,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct FreightData {
    id: Uuid,
    ticket_id: Option<Uuid>,
    carrier_id: Uuid,
    #[schema(value_type = schemas::FreightTerms)]
    terms: String,
    company_pays: bool,
    payment: Option<FreightPaymentData>,
    informed_value: Option<i64>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Freight> for FreightData {
    fn from(freight: &Freight) -> Self {
        Self {
            id: freight.id(),
            ticket_id: freight.ticket_id(),
            carrier_id: freight.carrier_id(),
            terms: freight.terms().as_str().to_string(),
            company_pays: freight.company_pays(),
            payment: freight.payment().map(|p| FreightPaymentData {
                method: p.method().as_str().to_string(),
                rate: p.rate(),
                measure: p.measure(),
                value: p.value(),
                due_on: p.due_on(),
            }),
            informed_value: freight.informed_value(),
            created_at: freight.created_at(),
            deleted_at: freight.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct FreightResponse {
    data: FreightData,
}

impl FreightResponse {
    fn of(freight: &Freight) -> ApiJson<Self> {
        ApiJson(Self {
            data: freight.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct FreightListResponse {
    data: Vec<FreightData>,
    meta: PageMeta,
}

#[utoipa::path(
    post, path = "/freights", tag = "finance",
    request_body = RegisterFreightBody,
    responses(
        (status = 201, description = "Frete registrado; quando a empresa paga, gera o título a pagar", body = FreightResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Ticket ou transportadora não encontrado", body = ErrorBody),
        (status = 422, description = "Dados inválidos", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterFreightBody>,
) -> Result<(StatusCode, ApiJson<FreightResponse>), UseCaseError> {
    let response = usecases
        .register_freight
        .handle(
            &actor,
            RegisterFreightRequest {
                ticket_id: body.ticket_id,
                fields: body.fields.into(),
            },
        )
        .await?;
    Ok((StatusCode::CREATED, FreightResponse::of(&response.data)))
}

#[utoipa::path(
    get, path = "/freights", tag = "finance",
    params(ListFreightsQuery),
    responses(
        (status = 200, description = "Os fretes, do mais recente", body = FreightListResponse),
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
    ApiQuery(query): ApiQuery<ListFreightsQuery>,
) -> Result<ApiJson<FreightListResponse>, UseCaseError> {
    let response = usecases
        .list_freights
        .handle(
            &actor,
            ListFreightsRequest {
                ticket_id: query.ticket_id,
                carrier_id: query.carrier_id,
                company_pays: query.company_pays,
                from: query.from,
                to: query.to,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(FreightListResponse {
        data: response.data.iter().map(FreightData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get, path = "/freights/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id do frete")),
    responses(
        (status = 200, description = "O frete", body = FreightResponse),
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
) -> Result<ApiJson<FreightResponse>, UseCaseError> {
    let response = usecases
        .get_freight
        .handle(&actor, GetFreightRequest { id })
        .await?;
    Ok(FreightResponse::of(&response.data))
}

#[utoipa::path(
    patch, path = "/freights/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id do frete")),
    request_body = UpdateFreightBody,
    responses(
        (status = 200, description = "Frete alterado; o título a pagar acompanha", body = FreightResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Frete, ticket ou transportadora não encontrado", body = ErrorBody),
        (status = 409, description = "O frete ou o título mudou nesse meio-tempo", body = ErrorBody),
        (status = 422, description = "Dados inválidos ou `title_has_settlements`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateFreightBody>,
) -> Result<ApiJson<FreightResponse>, UseCaseError> {
    let response = usecases
        .update_freight
        .handle(
            &actor,
            UpdateFreightRequest {
                id,
                changes: body.into(),
            },
        )
        .await?;
    Ok(FreightResponse::of(&response.data))
}

#[utoipa::path(
    delete, path = "/freights/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id do frete")),
    responses(
        (status = 200, description = "Frete removido, com o seu título a pagar", body = FreightResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "O frete ou o título mudou nesse meio-tempo", body = ErrorBody),
        (status = 422, description = "`title_has_settlements`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<FreightResponse>, UseCaseError> {
    let response = usecases
        .remove_freight
        .handle(&actor, RemoveFreightRequest { id })
        .await?;
    Ok(FreightResponse::of(&response.data))
}
