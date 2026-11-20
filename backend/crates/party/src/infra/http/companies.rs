use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiQuery, ErrorBody};
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, Caller, PageMeta, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{PageQuery, State as PartyState};
use crate::application::usecases::company::get::GetCompanyRequest;
use crate::application::usecases::company::list::ListCompaniesRequest;
use crate::application::usecases::company::register::RegisterCompanyRequest;
use crate::application::usecases::company::remove::RemoveCompanyRequest;
use crate::application::usecases::company::update::UpdateCompanyRequest;
use crate::enterprise::entities::Company;

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterCompanyBody {
    name: String,
    document: String,
    kind: CompanyKind,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateCompanyBody {
    name: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct CompanyData {
    id: Uuid,
    name: String,
    document: String,
    kind: CompanyKind,
    owner: bool,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl CompanyData {
    fn of(company: &Company, user_id: Option<Uuid>) -> Self {
        Self {
            id: company.id(),
            name: company.name().to_string(),
            document: company.document().as_str().to_string(),
            kind: company.kind(),
            owner: user_id.is_some_and(|id| company.is_owner(id)),
            created_at: company.created_at(),
            deleted_at: company.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct CompanyResponse {
    data: CompanyData,
}

impl CompanyResponse {
    fn of(company: &Company, user_id: Option<Uuid>) -> ApiJson<Self> {
        ApiJson(Self {
            data: CompanyData::of(company, user_id),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct CompanyListResponse {
    data: Vec<CompanyData>,
    meta: PageMeta,
}

#[utoipa::path(
    post,
    path = "/companies",
    tag = "party",
    request_body = RegisterCompanyBody,
    responses(
        (status = 201, description = "Empresa criada, com o usuário como dono", body = CompanyResponse),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos, ou `document_in_use`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn register(
    State(usecases): PartyState,
    caller: Caller,
    ApiJson(body): ApiJson<RegisterCompanyBody>,
) -> Result<(StatusCode, ApiJson<CompanyResponse>), UseCaseError> {
    let response = usecases
        .register_company
        .handle(
            &caller,
            RegisterCompanyRequest {
                name: body.name,
                document: body.document,
                kind: body.kind,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        CompanyResponse::of(&response.data, caller.user_id()),
    ))
}

#[utoipa::path(
    get,
    path = "/companies",
    tag = "party",
    params(PageQuery),
    responses(
        (status = 200, description = "As empresas de que o usuário é membro", body = CompanyListResponse),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Paginação inválida", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn list(
    State(usecases): PartyState,
    caller: Caller,
    ApiQuery(query): ApiQuery<PageQuery>,
) -> Result<ApiJson<CompanyListResponse>, UseCaseError> {
    let response = usecases
        .list_companies
        .handle(
            &caller,
            ListCompaniesRequest {
                page: query.page_request()?,
            },
        )
        .await?;
    Ok(ApiJson(CompanyListResponse {
        data: response
            .data
            .iter()
            .map(|company| CompanyData::of(company, caller.user_id()))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/company",
    tag = "party",
    responses(
        (status = 200, description = "A empresa ativa", body = CompanyResponse),
        (status = 400, description = "Nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get(
    State(usecases): PartyState,
    actor: Actor,
) -> Result<ApiJson<CompanyResponse>, UseCaseError> {
    let response = usecases
        .get_company
        .handle(&actor, GetCompanyRequest)
        .await?;
    Ok(CompanyResponse::of(&response.data, actor.user_id()))
}

#[utoipa::path(
    patch,
    path = "/company",
    tag = "party",
    request_body = UpdateCompanyBody,
    responses(
        (status = 200, description = "Empresa alterada", body = CompanyResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update(
    State(usecases): PartyState,
    actor: Actor,
    ApiJson(body): ApiJson<UpdateCompanyBody>,
) -> Result<ApiJson<CompanyResponse>, UseCaseError> {
    let response = usecases
        .update_company
        .handle(&actor, UpdateCompanyRequest { name: body.name })
        .await?;
    Ok(CompanyResponse::of(&response.data, actor.user_id()))
}

#[utoipa::path(
    delete,
    path = "/company",
    tag = "party",
    responses(
        (status = 200, description = "Empresa removida", body = CompanyResponse),
        (status = 400, description = "Nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Somente o dono", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove(
    State(usecases): PartyState,
    actor: Actor,
) -> Result<ApiJson<CompanyResponse>, UseCaseError> {
    let response = usecases
        .remove_company
        .handle(&actor, RemoveCompanyRequest)
        .await?;
    Ok(CompanyResponse::of(&response.data, actor.user_id()))
}
