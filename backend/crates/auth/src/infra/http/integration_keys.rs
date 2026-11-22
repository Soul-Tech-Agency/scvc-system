use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ActiveCompanyKind, ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::UseCases;
use crate::application::usecases::integration_key::get::GetIntegrationKeyRequest;
use crate::application::usecases::integration_key::list::ListIntegrationKeysRequest;
use crate::application::usecases::integration_key::register::RegisterIntegrationKeyRequest;
use crate::application::usecases::integration_key::remove::RemoveIntegrationKeyRequest;
use crate::application::usecases::integration_key::update::UpdateIntegrationKeyRequest;
use crate::enterprise::entities::integration_key::IntegrationKey;

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterIntegrationKeyBody {
    #[schema(max_length = 100)]
    pub name: String,
    pub permissions: Vec<String>,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateIntegrationKeyBody {
    #[schema(max_length = 100)]
    pub name: Option<String>,
    pub permissions: Option<Vec<String>>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct IntegrationKeyData {
    pub id: Uuid,
    pub name: String,
    pub last_four: String,
    pub permissions: Vec<String>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

impl From<&IntegrationKey> for IntegrationKeyData {
    fn from(key: &IntegrationKey) -> Self {
        Self {
            id: key.id(),
            name: key.name().to_string(),
            last_four: key.last_four().to_string(),
            permissions: key
                .permissions()
                .iter()
                .map(|permission| permission.as_str().to_string())
                .collect(),
            created_by: key.created_by(),
            created_at: key.created_at(),
            revoked_at: key.revoked_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct IntegrationKeyResponse {
    pub data: IntegrationKeyData,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct NewIntegrationKeyResponse {
    pub data: IntegrationKeyData,
    pub key: String,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct IntegrationKeyListResponse {
    pub data: Vec<IntegrationKeyData>,
    pub meta: PageMeta,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct IntegrationKeyListQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[utoipa::path(
    post,
    path = "/integration-keys",
    tag = "auth",
    request_body = RegisterIntegrationKeyBody,
    responses(
        (status = 201, description = "Chave criada; `key` só é mostrada desta vez", body = NewIntegrationKeyResponse),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão, ou permissões que o membro não tem", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos, ou `name_in_use`, `permission_not_for_company_kind`", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register_integration_key(
    State(usecases): State<Arc<UseCases>>,
    actor: Actor,
    ActiveCompanyKind(company_kind): ActiveCompanyKind,
    ApiJson(body): ApiJson<RegisterIntegrationKeyBody>,
) -> Result<(StatusCode, ApiJson<NewIntegrationKeyResponse>), UseCaseError> {
    let response = usecases
        .register_integration_key
        .handle(
            &actor,
            RegisterIntegrationKeyRequest {
                name: body.name,
                permissions: body.permissions,
                company_kind,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        ApiJson(NewIntegrationKeyResponse {
            data: IntegrationKeyData::from(&response.data),
            key: response.key,
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/integration-keys",
    tag = "auth",
    params(IntegrationKeyListQuery),
    responses(
        (status = 200, description = "Chaves ativas da empresa", body = IntegrationKeyListResponse),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Paginação inválida", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list_integration_keys(
    State(usecases): State<Arc<UseCases>>,
    actor: Actor,
    ApiQuery(query): ApiQuery<IntegrationKeyListQuery>,
) -> Result<ApiJson<IntegrationKeyListResponse>, UseCaseError> {
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = usecases
        .list_integration_keys
        .handle(&actor, ListIntegrationKeysRequest { page })
        .await?;
    Ok(ApiJson(IntegrationKeyListResponse {
        data: response.data.iter().map(IntegrationKeyData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/integration-keys/{id}",
    tag = "auth",
    params(("id" = Uuid, Path, description = "Id da chave")),
    responses(
        (status = 200, description = "A chave, sem o segredo", body = IntegrationKeyResponse),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Chave não encontrada", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get_integration_key(
    State(usecases): State<Arc<UseCases>>,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<IntegrationKeyResponse>, UseCaseError> {
    let response = usecases
        .get_integration_key
        .handle(&actor, GetIntegrationKeyRequest { id })
        .await?;
    Ok(ApiJson(IntegrationKeyResponse {
        data: IntegrationKeyData::from(&response.data),
    }))
}

#[utoipa::path(
    patch,
    path = "/integration-keys/{id}",
    tag = "auth",
    params(("id" = Uuid, Path, description = "Id da chave")),
    request_body = UpdateIntegrationKeyBody,
    responses(
        (status = 200, description = "Chave alterada", body = IntegrationKeyResponse),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão, ou permissões que o membro não tem", body = ErrorBody),
        (status = 404, description = "Chave não encontrada", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos, ou `name_in_use`, `permission_not_for_company_kind`", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update_integration_key(
    State(usecases): State<Arc<UseCases>>,
    actor: Actor,
    ActiveCompanyKind(company_kind): ActiveCompanyKind,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateIntegrationKeyBody>,
) -> Result<ApiJson<IntegrationKeyResponse>, UseCaseError> {
    let response = usecases
        .update_integration_key
        .handle(
            &actor,
            UpdateIntegrationKeyRequest {
                id,
                name: body.name,
                permissions: body.permissions,
                company_kind,
            },
        )
        .await?;
    Ok(ApiJson(IntegrationKeyResponse {
        data: IntegrationKeyData::from(&response.data),
    }))
}

#[utoipa::path(
    delete,
    path = "/integration-keys/{id}",
    tag = "auth",
    params(("id" = Uuid, Path, description = "Id da chave")),
    responses(
        (status = 200, description = "Chave revogada", body = IntegrationKeyResponse),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Chave não encontrada", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove_integration_key(
    State(usecases): State<Arc<UseCases>>,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<IntegrationKeyResponse>, UseCaseError> {
    let response = usecases
        .remove_integration_key
        .handle(&actor, RemoveIntegrationKeyRequest { id })
        .await?;
    Ok(ApiJson(IntegrationKeyResponse {
        data: IntegrationKeyData::from(&response.data),
    }))
}
