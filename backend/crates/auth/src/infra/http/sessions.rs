use std::sync::Arc;

use axum::Extension;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Caller, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::UseCases;
use super::cookie::{expired_session_cookie, session_cookie};
use super::extensions::{ClientInfo, CurrentSession};
use crate::application::usecases::session::list::ListSessionsRequest;
use crate::application::usecases::session::register::RegisterSessionRequest;
use crate::application::usecases::session::remove::RemoveSessionRequest;
use crate::application::usecases::session::remove_all::RemoveAllSessionsRequest;
use crate::enterprise::entities::session::Session;

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterSessionBody {
    pub contact: String,
    pub code: String,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct SessionData {
    pub id: Uuid,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub current: bool,
}

impl SessionData {
    fn new(session: &Session, current: bool) -> Self {
        Self {
            id: session.id(),
            ip: session.ip().map(str::to_string),
            user_agent: session.user_agent().map(str::to_string),
            created_at: session.created_at(),
            expires_at: session.expires_at(),
            ended_at: session.ended_at(),
            current,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct SessionResponse {
    pub data: SessionData,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct SessionListResponse {
    pub data: Vec<SessionData>,
    pub meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct EndedSessionsData {
    pub ended: u64,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct EndedSessionsResponse {
    pub data: EndedSessionsData,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct SessionListQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

fn current_id(current: Option<Extension<CurrentSession>>) -> Option<Uuid> {
    current.map(|Extension(session)| session.id)
}

#[utoipa::path(
    post,
    path = "/auth/sessions",
    tag = "auth",
    request_body = RegisterSessionBody,
    responses(
        (status = 201, description = "Sessão aberta; o cookie `session` vem em Set-Cookie", body = SessionResponse),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 422, description = "`invalid_code`: código errado, expirado ou contato inexistente", body = ErrorBody),
        (status = 429, description = "Muitas tentativas", body = ErrorBody),
    ),
    security(())
)]
pub(crate) async fn register_session(
    State(usecases): State<Arc<UseCases>>,
    caller: Caller,
    client: Option<Extension<ClientInfo>>,
    ApiJson(body): ApiJson<RegisterSessionBody>,
) -> Result<Response, UseCaseError> {
    let client = client.map(|Extension(client)| client).unwrap_or_default();
    let response = usecases
        .register_session
        .handle(
            &caller,
            RegisterSessionRequest {
                contact: body.contact,
                code: body.code,
                ip: client.ip,
                user_agent: client.user_agent,
            },
        )
        .await?;
    let cookie = session_cookie(&response.token)?;
    Ok((
        StatusCode::CREATED,
        [(SET_COOKIE, cookie)],
        ApiJson(SessionResponse {
            data: SessionData::new(&response.data, true),
        }),
    )
        .into_response())
}

#[utoipa::path(
    get,
    path = "/auth/sessions",
    tag = "auth",
    params(SessionListQuery),
    responses(
        (status = 200, description = "Sessões ativas do usuário", body = SessionListResponse),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Somente usuários", body = ErrorBody),
        (status = 422, description = "Paginação inválida", body = ErrorBody),
        (status = 429, description = "Muitas tentativas", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn list_sessions(
    State(usecases): State<Arc<UseCases>>,
    caller: Caller,
    current: Option<Extension<CurrentSession>>,
    ApiQuery(query): ApiQuery<SessionListQuery>,
) -> Result<ApiJson<SessionListResponse>, UseCaseError> {
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = usecases
        .list_sessions
        .handle(
            &caller,
            ListSessionsRequest {
                current_session_id: current_id(current),
                page,
            },
        )
        .await?;
    Ok(ApiJson(SessionListResponse {
        data: response
            .data
            .iter()
            .map(|item| SessionData::new(&item.session, item.current))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    delete,
    path = "/auth/sessions",
    tag = "auth",
    responses(
        (status = 200, description = "Todas as sessões do usuário encerradas, inclusive a atual; o cookie é apagado", body = EndedSessionsResponse),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Somente usuários", body = ErrorBody),
        (status = 429, description = "Muitas tentativas", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn remove_all_sessions(
    State(usecases): State<Arc<UseCases>>,
    caller: Caller,
) -> Result<Response, UseCaseError> {
    let response = usecases
        .remove_all_sessions
        .handle(&caller, RemoveAllSessionsRequest {})
        .await?;
    Ok((
        [(SET_COOKIE, expired_session_cookie())],
        ApiJson(EndedSessionsResponse {
            data: EndedSessionsData {
                ended: response.data,
            },
        }),
    )
        .into_response())
}

#[utoipa::path(
    delete,
    path = "/auth/sessions/current",
    tag = "auth",
    responses(
        (status = 200, description = "Sessão atual encerrada (sair); o cookie é apagado", body = SessionResponse),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Somente usuários", body = ErrorBody),
        (status = 404, description = "Sessão não encontrada", body = ErrorBody),
        (status = 429, description = "Muitas tentativas", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn remove_current_session(
    State(usecases): State<Arc<UseCases>>,
    caller: Caller,
    current: Option<Extension<CurrentSession>>,
) -> Result<Response, UseCaseError> {
    let response = usecases
        .remove_session
        .handle(
            &caller,
            RemoveSessionRequest {
                id: current_id(current),
            },
        )
        .await?;
    Ok((
        [(SET_COOKIE, expired_session_cookie())],
        ApiJson(SessionResponse {
            data: SessionData::new(&response.data, true),
        }),
    )
        .into_response())
}

#[utoipa::path(
    delete,
    path = "/auth/sessions/{id}",
    tag = "auth",
    params(("id" = Uuid, Path, description = "Id da sessão")),
    responses(
        (status = 200, description = "Sessão encerrada; se for a atual, o cookie é apagado", body = SessionResponse),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Somente usuários", body = ErrorBody),
        (status = 404, description = "Sessão não encontrada", body = ErrorBody),
        (status = 429, description = "Muitas tentativas", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn remove_session(
    State(usecases): State<Arc<UseCases>>,
    caller: Caller,
    current: Option<Extension<CurrentSession>>,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Response, UseCaseError> {
    let is_current = current_id(current) == Some(id);
    let response = usecases
        .remove_session
        .handle(&caller, RemoveSessionRequest { id: Some(id) })
        .await?;
    let body = ApiJson(SessionResponse {
        data: SessionData::new(&response.data, is_current),
    });
    if is_current {
        Ok(([(SET_COOKIE, expired_session_cookie())], body).into_response())
    } else {
        Ok(body.into_response())
    }
}
