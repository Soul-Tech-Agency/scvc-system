use axum::extract::State;
use axum::http::header;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{PageQuery, State as PartyState};
use crate::application::repositories::MemberDetails;
use crate::application::usecases::member::get::GetMemberRequest;
use crate::application::usecases::member::get_own::{GetOwnMembershipRequest, OwnMembership};
use crate::application::usecases::member::list::ListMembersRequest;
use crate::application::usecases::member::purge::PurgeMemberRequest;
use crate::application::usecases::member::remove::RemoveMemberRequest;
use crate::application::usecases::member::update::UpdateMemberRequest;
use crate::enterprise::value_objects::Role;

#[derive(Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MemberRole {
    Owner,
    Restricted,
}

impl From<Role> for MemberRole {
    fn from(role: Role) -> Self {
        match role {
            Role::Owner => Self::Owner,
            Role::Restricted => Self::Restricted,
        }
    }
}

impl From<MemberRole> for Role {
    fn from(role: MemberRole) -> Self {
        match role {
            MemberRole::Owner => Self::Owner,
            MemberRole::Restricted => Self::Restricted,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateMemberBody {
    role: Option<MemberRole>,
    permissions: Option<Vec<String>>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct MemberData {
    id: Uuid,
    user_id: Uuid,
    name: String,
    email: String,
    phone: Option<String>,
    role: MemberRole,
    permissions: Vec<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<MemberDetails> for MemberData {
    fn from(details: MemberDetails) -> Self {
        let member = details.member;
        Self {
            id: member.id(),
            user_id: member.user_id(),
            name: details.name,
            email: details.email.as_str().to_string(),
            phone: details.phone.map(|phone| phone.as_str().to_string()),
            role: member.role().into(),
            permissions: member
                .permissions()
                .iter()
                .map(|permission| permission.as_str().to_string())
                .collect(),
            created_at: member.created_at(),
            deleted_at: member.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct MemberResponse {
    data: MemberData,
}

impl MemberResponse {
    fn of(details: MemberDetails) -> ApiJson<Self> {
        ApiJson(Self {
            data: details.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct MemberListResponse {
    data: Vec<MemberData>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct OwnMembershipData {
    company_id: Uuid,
    company_name: String,
    company_kind: CompanyKind,
    role: MemberRole,
    permissions: Vec<String>,
}

impl From<OwnMembership> for OwnMembershipData {
    fn from(membership: OwnMembership) -> Self {
        Self {
            company_id: membership.company_id,
            company_name: membership.company_name,
            company_kind: membership.company_kind,
            role: membership.role.into(),
            permissions: membership.permissions,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct OwnMembershipResponse {
    data: OwnMembershipData,
}

#[utoipa::path(
    get,
    path = "/me/membership",
    tag = "party",
    responses(
        (status = 200, description = "O vínculo do próprio usuário com a empresa ativa: papel, permissões efetivas (só as que valem para o tipo da empresa; para o dono, todas essas) e o tipo da empresa", body = OwnMembershipResponse,
            headers(("Cache-Control" = String, description = "no-store"))),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Não é membro da empresa, ou chave de integração", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn get_own(
    State(usecases): PartyState,
    actor: Actor,
) -> Result<
    (
        [(header::HeaderName, &'static str); 1],
        ApiJson<OwnMembershipResponse>,
    ),
    UseCaseError,
> {
    let response = usecases
        .get_own_membership
        .handle(&actor, GetOwnMembershipRequest)
        .await?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        ApiJson(OwnMembershipResponse {
            data: response.data.into(),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/members",
    tag = "party",
    params(PageQuery),
    responses(
        (status = 200, description = "Os membros da empresa ativa; `phone` só para o dono, quem tem `member_contact:read` e o próprio membro", body = MemberListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Paginação inválida", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list(
    State(usecases): PartyState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PageQuery>,
) -> Result<ApiJson<MemberListResponse>, UseCaseError> {
    let response = usecases
        .list_members
        .handle(
            &actor,
            ListMembersRequest {
                page: query.page_request()?,
            },
        )
        .await?;
    Ok(ApiJson(MemberListResponse {
        data: response.data.into_iter().map(MemberData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/members/{id}",
    tag = "party",
    params(("id" = Uuid, Path, description = "Id do membro")),
    responses(
        (status = 200, description = "O membro; `phone` só para o dono, quem tem `member_contact:read` e o próprio membro", body = MemberResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<MemberResponse>, UseCaseError> {
    let response = usecases
        .get_member
        .handle(&actor, GetMemberRequest { id })
        .await?;
    Ok(MemberResponse::of(response.data))
}

#[utoipa::path(
    patch,
    path = "/members/{id}",
    tag = "party",
    params(("id" = Uuid, Path, description = "Id do membro")),
    request_body = UpdateMemberBody,
    responses(
        (status = 200, description = "Membro alterado", body = MemberResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão, ou permissão que o autor não tem, ou mudança de dono por quem não é dono", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos, ou `last_owner`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateMemberBody>,
) -> Result<ApiJson<MemberResponse>, UseCaseError> {
    let response = usecases
        .update_member
        .handle(
            &actor,
            UpdateMemberRequest {
                id,
                role: body.role.map(Role::from),
                permissions: body.permissions,
            },
        )
        .await?;
    Ok(MemberResponse::of(response.data))
}

#[utoipa::path(
    delete,
    path = "/members/{id}",
    tag = "party",
    params(("id" = Uuid, Path, description = "Id do membro")),
    responses(
        (status = 200, description = "Membro removido", body = MemberResponse),
        (status = 400, description = "Nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "`last_owner`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<MemberResponse>, UseCaseError> {
    let response = usecases
        .remove_member
        .handle(&actor, RemoveMemberRequest { id })
        .await?;
    Ok(MemberResponse::of(response.data))
}

#[utoipa::path(
    post,
    path = "/members/{id}/purge",
    tag = "party",
    params(("id" = Uuid, Path, description = "Id do membro")),
    responses(
        (status = 200, description = "Membro apagado; o membro como era antes", body = MemberResponse),
        (status = 400, description = "Nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Somente o dono", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "`last_owner`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn purge(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<MemberResponse>, UseCaseError> {
    let response = usecases
        .purge_member
        .handle(&actor, PurgeMemberRequest { id })
        .await?;
    Ok(MemberResponse::of(response.data))
}
