use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::Actor;
use shared_kernel::http::{ApiPath, ApiQuery};
use shared_kernel::http::{ErrorBody, IdempotentJson};
use shared_kernel::{PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::usecases::encontro::{
    EncontroCandidate, EncontroCandidatesUseCase, EncontroSide, EncontroSideInput,
    RegisterEncontroRequest, RegisterEncontroResponse, RegisterEncontroUseCase, authorize,
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EncontroPurpose {
    Encontro,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EncontroSideRefBody {
    title_id: Uuid,
    #[schema(example = 1, minimum = 1)]
    installment_number: i16,
    /// The title's version the screen read
    #[schema(example = 3)]
    version: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterEncontroBody {
    purpose: EncontroPurpose,
    payable: EncontroSideRefBody,
    receivable: EncontroSideRefBody,
    /// Cents, above 0 and at most what is open on each of the two installments
    #[schema(example = 100_000, minimum = 1)]
    amount: i64,
    /// The date of the agreement: today (Brasília) or earlier, not before either title's issue date
    #[schema(example = "2026-12-14")]
    settled_on: NaiveDate,
    /// Trimmed; 1 to 200 characters; no control or invisible character
    #[schema(example = "Acordo com o parceiro", min_length = 1, max_length = 200)]
    reason: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EncontroSideData {
    title_id: Uuid,
    #[schema(example = "payable")]
    kind: &'static str,
    /// `null` for who lacks `title:read`
    description: Option<String>,
    installment_number: i16,
    settlement_id: Uuid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EncontroData {
    id: Uuid,
    purpose: EncontroPurpose,
    amount: i64,
    settled_on: NaiveDate,
    reason: Option<String>,
    partner_id: Uuid,
    /// `null` without `title:read` and `partner:read`
    partner_name: Option<String>,
    payable: EncontroSideData,
    receivable: EncontroSideData,
    /// `null` for who lacks `title:read`
    created_by_name: Option<String>,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EncontroBody {
    data: EncontroData,
}

fn side(side: EncontroSide) -> EncontroSideData {
    EncontroSideData {
        title_id: side.title_id,
        kind: side.kind.as_str(),
        description: side.description,
        installment_number: side.installment_number,
        settlement_id: side.settlement_id,
    }
}

fn input(side: EncontroSideRefBody) -> EncontroSideInput {
    EncontroSideInput {
        title_id: side.title_id,
        installment_number: side.installment_number,
        version: side.version,
    }
}

impl From<RegisterEncontroResponse> for EncontroBody {
    fn from(response: RegisterEncontroResponse) -> Self {
        let offset = response.offset;
        Self {
            data: EncontroData {
                id: offset.id(),
                purpose: EncontroPurpose::Encontro,
                amount: offset.amount(),
                settled_on: offset.settled_on(),
                reason: offset.reason().map(str::to_string),
                partner_id: response.partner_id,
                partner_name: response.partner_name,
                payable: side(response.payable),
                receivable: side(response.receivable),
                created_by_name: response.created_by_name,
                created_at: offset.created_at(),
            },
        }
    }
}

#[utoipa::path(
    post,
    path = "/offsets",
    operation_id = "finance_offset_register",
    tag = "finance",
    security(("session" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per register, sent again with every retry of the same request. For 7 days, the same key and body answer what the first request saved, and save nothing")),
    request_body = RegisterEncontroBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the encontro the first request saved; nothing is saved", body = EncontroBody),
        (status = 201, description = "The encontro: one offset (`encontro`) and one settlement on each of the two installments; no account and no transaction. Without `title:read` the descriptions, `created_by_name` and `partner_name` are `null`; `partner_name` also needs `partner:read`", body = EncontroBody),
        (status = 400, description = "Malformed request or `Idempotency-Key`, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create`, or an integration key; or, for who isn't an owner, a sócio's accounts, or a payable of his own, of an integration or of unknown author created at or after the receivable, or a bill someone else paid (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such title or installment in the company, the title was removed, or it is a payroll title the caller can't see (`not_found`)", body = ErrorBody),
        (status = 409, description = "A title changed since its `version` or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`invalid` (amount, date, reason); `encontro_title_kinds`, `encontro_title_excluded`, `offset_title_intercompany`, `encontro_partner_mismatch`, `encontro_partner_purged`, `encontro_shareholder_mark`, `settlement_exceeds_installment`, `period_closed`; `idempotency_key_reused`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    request: Result<IdempotentJson<RegisterEncontroBody>, Response>,
) -> Response {
    if let Err(error) = authorize(&actor) {
        return error.into_response();
    }
    let (request, retry) = match request {
        Ok(IdempotentJson(request, retry)) => (request, retry),
        Err(rejection) => return rejection,
    };
    let EncontroPurpose::Encontro = request.purpose;
    match RegisterEncontroUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            RegisterEncontroRequest {
                payable: input(request.payable),
                receivable: input(request.receivable),
                amount: request.amount,
                settled_on: request.settled_on,
                reason: request.reason,
                retry,
            },
        )
        .await
    {
        Ok(response) => {
            let status = if response.replayed {
                StatusCode::OK
            } else {
                StatusCode::CREATED
            };
            (status, Json(EncontroBody::from(response))).into_response()
        }
        Err(error) => error.into_response(),
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EncontroCandidateData {
    title_id: Uuid,
    #[schema(example = "receivable")]
    kind: &'static str,
    description: String,
    installment_number: i16,
    due_on: NaiveDate,
    open_amount: i64,
    version: i64,
    /// The earliest `settled_on` with this candidate
    earliest_on: NaiveDate,
    /// `own`, `unknown`, `integration` or `paid_by_other` when only an owner may record the pair
    #[schema(required = true)]
    owner_reason: Option<&'static str>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EncontroCandidateListBody {
    data: Vec<EncontroCandidateData>,
    /// Counts accounts, not installments
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EncontroCandidateQuery {
    /// The title's installment to offset: a bill someone else paid is owed to that person. Without
    /// it, the first one still open
    #[param(minimum = 1, example = 1)]
    installment_number: Option<i16>,
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

impl From<EncontroCandidate> for EncontroCandidateData {
    fn from(candidate: EncontroCandidate) -> Self {
        Self {
            title_id: candidate.title_id,
            kind: candidate.kind.as_str(),
            description: candidate.description,
            installment_number: candidate.installment_number,
            due_on: candidate.due_on,
            open_amount: candidate.open_amount,
            version: candidate.version,
            earliest_on: candidate.earliest_on,
            owner_reason: candidate.owner_reason.map(|reason| reason.as_str()),
        }
    }
}

#[utoipa::path(
    get,
    path = "/titles/{id}/encontro-candidates",
    operation_id = "finance_offset_encontro_candidates",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The title's id"), EncontroCandidateQuery),
    responses(
        (status = 200, description = "The open installments of the other kind, of the same partner, that can be offset with the title, paged by account", body = EncontroCandidateListBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create` or `title:read`, an integration key, or a sócio's title for who isn't an owner (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such title or installment in the company, it was removed, or it is a payroll title the caller can't see (`not_found`)", body = ErrorBody),
        (status = 422, description = "The title can't be offset, or invalid page (`invalid`): `encontro_title_excluded`, `offset_title_intercompany`, `encontro_partner_mismatch` (no partner), `encontro_partner_purged`, `encontro_shareholder_mark`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn candidates(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<EncontroCandidateQuery>,
) -> Result<Json<EncontroCandidateListBody>, UseCaseError> {
    let request = PageRequest::new(query.page, query.per_page)?;
    let found = EncontroCandidatesUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, id, query.installment_number, request)
        .await?;
    Ok(Json(EncontroCandidateListBody {
        meta: PageMeta::new(&request, found.total),
        data: found
            .candidates
            .into_iter()
            .map(EncontroCandidateData::from)
            .collect(),
    }))
}
