use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiQuery, ErrorBody};
use shared_kernel::value_objects::{CompanyKind, Permission};
use shared_kernel::{Actor, Caller, PageMeta, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::PartyState;
use super::common::{MemberRole, PageQuery};
use crate::application::usecases::company::get::GetCompanyRequest;
use crate::application::usecases::company::list::ListCompaniesRequest;
use crate::application::usecases::company::register::RegisterCompanyRequest;
use crate::application::usecases::company::remove::RemoveCompanyRequest;
use crate::application::usecases::company::update::UpdateCompanyRequest;
use crate::enterprise::entities::company::Company;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterCompanyBody {
    #[schema(example = "Cerealista Boa Safra")]
    name: String,
    #[schema(example = "11.222.333/0001-81")]
    document: String,
    kind: CompanyKind,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateCompanyBody {
    name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MembershipData {
    member_id: Uuid,
    role: MemberRole,
    #[schema(example = json!(["partner:read"]))]
    permissions: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyData {
    id: Uuid,
    name: String,
    #[schema(example = "11222333000181")]
    document: String,
    kind: CompanyKind,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    membership: Option<MembershipData>,
}

impl CompanyData {
    fn new(company: &Company, user_id: Option<Uuid>) -> Self {
        let membership = user_id
            .and_then(|user_id| company.active_member_of(user_id))
            .map(|member| MembershipData {
                member_id: member.id(),
                role: member.role().into(),
                permissions: member
                    .permissions()
                    .iter()
                    .map(|permission| Permission::as_str(permission).to_string())
                    .collect(),
            });

        Self {
            id: company.id(),
            name: company.name().to_string(),
            document: company.document().as_str().to_string(),
            kind: company.kind(),
            created_at: company.created_at(),
            deleted_at: company.deleted_at(),
            membership,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyBody {
    data: CompanyData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyListBody {
    data: Vec<CompanyData>,
    meta: PageMeta,
}

fn body(company: &Company, caller: &Caller) -> Json<CompanyBody> {
    Json(CompanyBody {
        data: CompanyData::new(company, caller.user_id()),
    })
}

#[utoipa::path(
    post,
    path = "/companies",
    tag = "party",
    security(("session" = [])),
    request_body = RegisterCompanyBody,
    responses(
        (status = 201, description = "The company, with the caller as its owner", body = CompanyBody),
        (status = 400, description = "Malformed request (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a confirmed user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The user no longer exists (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another company has this document (`company_document_in_use`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): PartyState,
    caller: Caller,
    ApiJson(request): ApiJson<RegisterCompanyBody>,
) -> Result<(StatusCode, Json<CompanyBody>), UseCaseError> {
    let response = usecases
        .register_company
        .handle(
            &caller,
            RegisterCompanyRequest {
                name: request.name,
                document: request.document,
                kind: request.kind,
            },
        )
        .await?;

    Ok((StatusCode::CREATED, body(&response.data, &caller)))
}

#[utoipa::path(
    get,
    path = "/companies",
    tag = "party",
    security(("session" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "The active companies the user is a member of, newest first, each with the user's membership", body = CompanyListBody),
        (status = 400, description = "Malformed query (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PartyState,
    caller: Caller,
    ApiQuery(query): ApiQuery<PageQuery>,
) -> Result<Json<CompanyListBody>, UseCaseError> {
    let response = usecases
        .list_companies
        .handle(
            &caller,
            ListCompaniesRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;

    Ok(Json(CompanyListBody {
        data: response
            .data
            .iter()
            .map(|company| CompanyData::new(company, caller.user_id()))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/company",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(("X-Company-Id" = Option<Uuid>, Header, description = "The active company; required for users")),
    responses(
        (status = 200, description = "The active company, with the caller's membership (`null` for an integration key)", body = CompanyBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member of the company (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): PartyState,
    actor: Actor,
) -> Result<Json<CompanyBody>, UseCaseError> {
    let response = usecases
        .get_company
        .handle(&actor, GetCompanyRequest)
        .await?;
    Ok(body(&response.data, actor.caller()))
}

#[utoipa::path(
    patch,
    path = "/company",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(("X-Company-Id" = Option<Uuid>, Header, description = "The active company; required for users")),
    request_body = UpdateCompanyBody,
    responses(
        (status = 200, description = "The company with its new name; the document and the kind never change", body = CompanyBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `company:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 409, description = "The company was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): PartyState,
    actor: Actor,
    ApiJson(request): ApiJson<UpdateCompanyBody>,
) -> Result<Json<CompanyBody>, UseCaseError> {
    let response = usecases
        .update_company
        .handle(&actor, UpdateCompanyRequest { name: request.name })
        .await?;
    Ok(body(&response.data, actor.caller()))
}

#[utoipa::path(
    delete,
    path = "/company",
    tag = "party",
    security(("session" = [])),
    params(("X-Company-Id" = Option<Uuid>, Header, description = "The active company; required for users")),
    responses(
        (status = 200, description = "The company, removed; its members are kept", body = CompanyBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner removes the company (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 409, description = "The company was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): PartyState,
    actor: Actor,
) -> Result<Json<CompanyBody>, UseCaseError> {
    let response = usecases
        .remove_company
        .handle(&actor, RemoveCompanyRequest)
        .await?;
    Ok(body(&response.data, actor.caller()))
}
