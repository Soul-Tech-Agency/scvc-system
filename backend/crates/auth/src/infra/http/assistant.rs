use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, State};
use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, Caller, DomainError, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::NO_STORE;
use crate::application::usecases::assistant::AssistantPolicy;
use crate::application::usecases::assistant::decide::{
    DecideAuthorizationRequest, DecideAuthorizationUseCase, Decision,
};
use crate::application::usecases::assistant::get_authorization::{
    GetAuthorizationRequest, GetAuthorizationUseCase,
};
use crate::application::usecases::assistant::issue_confirmation::IssueConfirmationUseCase;
use crate::application::usecases::assistant::list_connections::{
    ConnectionView, ListConnectionsRequest, ListConnectionsUseCase,
};
use crate::application::usecases::assistant::remove_connection::{
    RemoveConnectionRequest, RemoveConnectionUseCase,
};
use crate::application::usecases::assistant::revoke_token::{
    RevokeTokenRequest, RevokeTokenUseCase,
};
use crate::application::usecases::assistant::start_authorization::{
    StartAuthorizationRequest, StartAuthorizationUseCase,
};
use crate::application::usecases::assistant::token::{TokenRequest, TokenUseCase};
use crate::enterprise::entities::assistant_connection::AssistantConnection;
use crate::enterprise::value_objects::assistant_scope::AssistantScope;
use crate::enterprise::value_objects::secret::{SecretHash, same};
use crate::infra::database::queries::authenticate_assistant_token;

pub struct AssistantUseCases {
    pub policy: AssistantPolicy,
    pub introspection_secret: SecretHash,
    pub pool: sqlx::PgPool,
    pub start_authorization: StartAuthorizationUseCase,
    pub get_authorization: GetAuthorizationUseCase,
    pub decide_authorization: DecideAuthorizationUseCase,
    pub token: TokenUseCase,
    pub revoke_token: RevokeTokenUseCase,
    pub list_connections: ListConnectionsUseCase,
    pub remove_connection: RemoveConnectionUseCase,
    pub issue_confirmation: IssueConfirmationUseCase,
}

type AssistantState = State<Arc<AssistantUseCases>>;

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthorizationServerMetadata {
    #[schema(example = "https://api.example.com")]
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    revocation_endpoint: String,
    #[schema(example = json!(["code"]))]
    response_types_supported: Vec<&'static str>,
    #[schema(example = json!(["authorization_code", "refresh_token"]))]
    grant_types_supported: Vec<&'static str>,
    #[schema(example = json!(["S256"]))]
    code_challenge_methods_supported: Vec<&'static str>,
    #[schema(example = json!(["none"]))]
    token_endpoint_auth_methods_supported: Vec<&'static str>,
    #[schema(example = json!(["none"]))]
    revocation_endpoint_auth_methods_supported: Vec<&'static str>,
    #[schema(example = json!(["read"]))]
    scopes_supported: Vec<&'static str>,
    client_id_metadata_document_supported: bool,
    authorization_response_iss_parameter_supported: bool,
}

#[utoipa::path(
    get,
    path = "/.well-known/oauth-authorization-server",
    operation_id = "auth_assistant_metadata",
    tag = "auth",
    responses(
        (status = 200, description = "OAuth 2.1 authorization server metadata (RFC 8414) for the AI assistant", body = AuthorizationServerMetadata),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn metadata(State(usecases): AssistantState) -> Json<AuthorizationServerMetadata> {
    let issuer = usecases.policy.issuer.clone();
    Json(AuthorizationServerMetadata {
        authorization_endpoint: format!("{issuer}/oauth/authorize"),
        token_endpoint: format!("{issuer}/oauth/token"),
        revocation_endpoint: format!("{issuer}/oauth/revoke"),
        issuer,
        response_types_supported: vec!["code"],
        grant_types_supported: vec!["authorization_code", "refresh_token"],
        code_challenge_methods_supported: vec!["S256"],
        token_endpoint_auth_methods_supported: vec!["none"],
        revocation_endpoint_auth_methods_supported: vec!["none"],
        scopes_supported: AssistantScope::OFFERED
            .iter()
            .map(AssistantScope::as_str)
            .collect(),
        client_id_metadata_document_supported: true,
        authorization_response_iss_parameter_supported: true,
    })
}

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AuthorizeQuery {
    response_type: Option<String>,
    client_id: Option<String>,
    redirect_uri: Option<String>,
    state: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    scope: Option<String>,
    resource: Option<String>,
}

#[utoipa::path(
    get,
    path = "/oauth/authorize",
    operation_id = "auth_assistant_authorize",
    tag = "auth",
    params(AuthorizeQuery),
    responses(
        (status = 303, description = "To the consent page (`/conectar-assistente?request=...`); to it with `request=invalid` when the client or its redirect is not trusted; or back to the client's redirect with `error` when a parameter is wrong"),
        (status = 400, description = "Malformed query (`bad_request`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn authorize(
    State(usecases): AssistantState,
    caller: Caller,
    ApiQuery(query): ApiQuery<AuthorizeQuery>,
) -> Result<Redirect, UseCaseError> {
    let response = usecases
        .start_authorization
        .handle(
            &caller,
            StartAuthorizationRequest {
                response_type: query.response_type,
                client_id: query.client_id,
                redirect_uri: query.redirect_uri,
                state: query.state,
                code_challenge: query.code_challenge,
                code_challenge_method: query.code_challenge_method,
                scope: query.scope,
                resource: query.resource,
            },
        )
        .await?;
    Ok(Redirect::to(&response.data))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OAuthError {
    #[schema(example = "invalid_grant")]
    error: &'static str,
    error_description: String,
}

fn oauth_error(error: UseCaseError) -> Response {
    let (status, code, description) = match error {
        UseCaseError::Domain(DomainError::Rule {
            code: "invalid_grant",
            message,
        }) => (StatusCode::BAD_REQUEST, "invalid_grant", message),
        UseCaseError::Domain(DomainError::Invalid { message, .. }) => {
            (StatusCode::BAD_REQUEST, "invalid_request", message)
        }
        other => {
            tracing::error!(error = %other, "assistant token request failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "server_error",
                "Erro inesperado.".to_string(),
            )
        }
    };
    (
        status,
        NO_STORE,
        Json(OAuthError {
            error: code,
            error_description: description,
        }),
    )
        .into_response()
}

fn malformed() -> Response {
    oauth_error(UseCaseError::Domain(DomainError::Invalid {
        field: "body",
        message: "Pedido do assistente inválido.".to_string(),
    }))
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct TokenForm {
    #[schema(example = "authorization_code")]
    grant_type: Option<String>,
    code: Option<String>,
    redirect_uri: Option<String>,
    client_id: Option<String>,
    code_verifier: Option<String>,
    refresh_token: Option<String>,
    resource: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct TokenBody {
    #[schema(example = "sca_c2VjcmV0LW9mLTMyLWJ5dGVz")]
    access_token: String,
    #[schema(example = "Bearer")]
    token_type: &'static str,
    #[schema(example = 3600)]
    expires_in: i64,
    #[schema(example = "scr_c2VjcmV0LW9mLTMyLWJ5dGVz")]
    refresh_token: String,
    #[schema(example = "read")]
    scope: &'static str,
}

#[utoipa::path(
    post,
    path = "/oauth/token",
    operation_id = "auth_assistant_token",
    tag = "auth",
    request_body(content = TokenForm, content_type = "application/x-www-form-urlencoded"),
    responses(
        (status = 200, description = "A new access token (1 hour) and refresh token (30 days); the refresh token is rotated on every use", body = TokenBody,
            headers(("Cache-Control" = String, description = "`no-store`"))),
        (status = 400, description = "OAuth error: `invalid_request`, or `invalid_grant` (a wrong, expired, or used code or refresh token; reusing a spent refresh token revokes the connection)", body = OAuthError),
        (status = 500, description = "OAuth `server_error`", body = OAuthError),
    )
)]
pub async fn token(
    State(usecases): AssistantState,
    caller: Caller,
    form: Result<Form<TokenForm>, FormRejection>,
) -> Response {
    let Ok(Form(form)) = form else {
        return malformed();
    };
    match usecases
        .token
        .handle(
            &caller,
            TokenRequest {
                grant_type: form.grant_type,
                code: form.code,
                redirect_uri: form.redirect_uri,
                client_id: form.client_id,
                code_verifier: form.code_verifier,
                refresh_token: form.refresh_token,
                resource: form.resource,
            },
        )
        .await
    {
        Ok(response) => (
            NO_STORE,
            Json(TokenBody {
                access_token: response.data.access_token,
                token_type: "Bearer",
                expires_in: response.data.expires_in,
                refresh_token: response.data.refresh_token,
                scope: response.data.scope.as_str(),
            }),
        )
            .into_response(),
        Err(error) => oauth_error(error),
    }
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct RevokeForm {
    token: Option<String>,
    client_id: Option<String>,
}

#[utoipa::path(
    post,
    path = "/oauth/revoke",
    operation_id = "auth_assistant_revoke",
    tag = "auth",
    request_body(content = RevokeForm, content_type = "application/x-www-form-urlencoded"),
    responses(
        (status = 200, description = "Revoked (RFC 7009): the token's whole connection ends; an unknown token also answers 200"),
        (status = 400, description = "OAuth `invalid_request`: no token", body = OAuthError),
        (status = 500, description = "OAuth `server_error`", body = OAuthError),
    )
)]
pub async fn revoke(
    State(usecases): AssistantState,
    caller: Caller,
    form: Result<Form<RevokeForm>, FormRejection>,
) -> Response {
    let Some(form) = form.ok().map(|Form(form)| form) else {
        return malformed();
    };
    let Some(token) = form.token else {
        return malformed();
    };
    match usecases
        .revoke_token
        .handle(
            &caller,
            RevokeTokenRequest {
                token,
                client_id: form.client_id,
            },
        )
        .await
    {
        Ok(response) => {
            tracing::debug!(
                revoked = response.data,
                "assistant token revocation handled"
            );
            (StatusCode::OK, NO_STORE).into_response()
        }
        Err(error) => oauth_error(error),
    }
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct IntrospectForm {
    token: Option<String>,
}

#[derive(Debug, Default, Serialize, ToSchema)]
pub struct IntrospectionBody {
    active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Uuid>)]
    sub: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    company_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    connection_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "read")]
    scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "https://mcp.example.com/mcp")]
    aud: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    client_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = 1761508800)]
    exp: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "Bearer")]
    token_type: Option<&'static str>,
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, secret) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| secret.trim())
}

#[utoipa::path(
    post,
    path = "/oauth/introspect",
    operation_id = "auth_assistant_introspect",
    tag = "auth",
    request_body(content = IntrospectForm, content_type = "application/x-www-form-urlencoded"),
    params(("Authorization" = String, Header, description = "`Bearer <MCP introspection secret>`: only the MCP server may introspect")),
    responses(
        (status = 200, description = "RFC 7662: `active` with the member (`sub`), company, connection, scope, and audience (`aud`, the MCP server's URL) of a live access token; only `active: false` otherwise. Each call counts as the connection's last use (written at most once a minute)", body = IntrospectionBody,
            headers(("Cache-Control" = String, description = "`no-store`"))),
        (status = 401, description = "Missing or wrong introspection secret (`unauthenticated`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn introspect(
    State(usecases): AssistantState,
    headers: HeaderMap,
    form: Result<Form<IntrospectForm>, FormRejection>,
) -> Result<Response, UseCaseError> {
    let allowed = bearer(&headers).is_some_and(|secret| {
        same(
            SecretHash::of(secret).as_str(),
            usecases.introspection_secret.as_str(),
        )
    });
    if !allowed {
        return Err(UseCaseError::Unauthenticated);
    }
    let token = form
        .ok()
        .and_then(|Form(form)| form.token)
        .unwrap_or_default();
    let body = match authenticate_assistant_token(&usecases.pool, &token).await? {
        Some(identity) => IntrospectionBody {
            active: true,
            sub: Some(identity.user_id),
            company_id: Some(identity.company_id),
            connection_id: Some(identity.connection_id),
            scope: Some(identity.scope),
            aud: Some(identity.resource),
            client_id: Some(identity.client_id),
            exp: Some(identity.expires_at.timestamp()),
            token_type: Some("Bearer"),
        },
        None => IntrospectionBody::default(),
    };
    Ok((NO_STORE, Json(body)).into_response())
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthorizationClient {
    #[schema(example = "https://claude.ai/oauth/mcp-oauth-client-metadata")]
    id: String,
    #[schema(example = "Claude")]
    name: String,
    #[schema(example = "claude.ai")]
    redirect_host: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthorizationCompany {
    id: Uuid,
    #[schema(example = "Cerealista Boa Safra")]
    name: String,
    owner: bool,
    assistant_enabled: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthorizationData {
    id: Uuid,
    client: AuthorizationClient,
    companies: Vec<AuthorizationCompany>,
    #[schema(example = json!(["read"]))]
    scopes: Vec<&'static str>,
    expires_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthorizationBody {
    data: AuthorizationData,
}

fn redirect_host(uri: &str) -> String {
    uri.split_once("://")
        .map_or(uri, |(_, rest)| rest)
        .split(['/', ':'])
        .next()
        .unwrap_or_default()
        .to_string()
}

#[utoipa::path(
    get,
    path = "/auth/assistant/authorizations/{id}",
    operation_id = "auth_assistant_authorization_get",
    tag = "auth",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The request id from `/conectar-assistente?request=`")),
    responses(
        (status = 200, description = "The pending request: the client, the member's companies with whether the owner enabled the assistant, and the scopes asked", body = AuthorizationBody),
        (status = 400, description = "Malformed id (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request, or it expired (10 minutes) or was already decided (`not_found`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get_authorization(
    State(usecases): AssistantState,
    caller: Caller,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<AuthorizationBody>, UseCaseError> {
    let view = usecases
        .get_authorization
        .handle(&caller, GetAuthorizationRequest { id })
        .await?
        .data;
    let params = view.authorization.params();
    Ok(Json(AuthorizationBody {
        data: AuthorizationData {
            id: view.authorization.id(),
            client: AuthorizationClient {
                id: params.client_id.clone(),
                name: params.client_name.clone(),
                redirect_host: redirect_host(&params.redirect_uri),
            },
            companies: view
                .companies
                .into_iter()
                .map(|company| AuthorizationCompany {
                    id: company.company_id,
                    name: company.name,
                    owner: company.owner,
                    assistant_enabled: company.assistant_enabled,
                })
                .collect(),
            scopes: params.scopes.iter().map(AssistantScope::as_str).collect(),
            expires_at: view.authorization.expires_at(),
        },
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConsentBody {
    company_id: Uuid,
    #[schema(example = "read")]
    scope: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RedirectData {
    #[schema(example = "https://claude.ai/api/mcp/auth_callback?code=...&iss=...&state=...")]
    redirect_to: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RedirectBody {
    data: RedirectData,
}

#[utoipa::path(
    post,
    path = "/auth/assistant/authorizations/{id}/consent",
    operation_id = "auth_assistant_authorization_consent",
    tag = "auth",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The request id")),
    request_body = ConsentBody,
    responses(
        (status = 200, description = "Allowed: `redirect_to` is the client's redirect with a one-time code (60 seconds); the frontend only follows it", body = RedirectBody,
            headers(("Cache-Control" = String, description = "`no-store`: the code is never cached"))),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member of that company, or not a user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request, or it expired or was already decided (`not_found`)", body = ErrorBody),
        (status = 409, description = "The owner has not enabled the assistant in that company (`assistant_disabled`), or the request was decided at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A scope the request did not ask (`invalid`, field `scope`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn consent(
    State(usecases): AssistantState,
    caller: Caller,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ConsentBody>,
) -> Result<impl IntoResponse, UseCaseError> {
    decide(
        &usecases,
        &caller,
        id,
        Decision::Allow {
            company_id: body.company_id,
            scope: body.scope,
        },
    )
    .await
}

#[utoipa::path(
    post,
    path = "/auth/assistant/authorizations/{id}/deny",
    operation_id = "auth_assistant_authorization_deny",
    tag = "auth",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The request id")),
    responses(
        (status = 200, description = "Refused: `redirect_to` is the client's redirect with `error=access_denied`", body = RedirectBody),
        (status = 400, description = "Malformed id (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request, or it expired or was already decided (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request was decided at the same time (`conflict`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn deny(
    State(usecases): AssistantState,
    caller: Caller,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, UseCaseError> {
    decide(&usecases, &caller, id, Decision::Deny).await
}

async fn decide(
    usecases: &AssistantUseCases,
    caller: &Caller,
    id: Uuid,
    decision: Decision,
) -> Result<impl IntoResponse + use<>, UseCaseError> {
    let response = usecases
        .decide_authorization
        .handle(caller, DecideAuthorizationRequest { id, decision })
        .await?;
    Ok((
        NO_STORE,
        Json(RedirectBody {
            data: RedirectData {
                redirect_to: response.data,
            },
        }),
    ))
}

#[derive(Debug, Default, Deserialize, ToSchema, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionViewParam {
    #[default]
    Own,
    Company,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ConnectionsQuery {
    #[param(inline)]
    view: Option<ConnectionViewParam>,
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConnectionData {
    id: Uuid,
    #[schema(example = "Claude")]
    client_name: String,
    user_id: Uuid,
    #[schema(example = "read")]
    scope: &'static str,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    last_used_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    revoked_at: Option<DateTime<Utc>>,
}

impl From<&AssistantConnection> for ConnectionData {
    fn from(connection: &AssistantConnection) -> Self {
        Self {
            id: connection.id,
            client_name: connection.client_name.clone(),
            user_id: connection.user_id,
            scope: connection.scope.as_str(),
            created_at: connection.created_at,
            last_used_at: connection.last_used_at,
            revoked_at: connection.revoked_at,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConnectionListBody {
    data: Vec<ConnectionData>,
    meta: PageMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConnectionBody {
    data: ConnectionData,
}

#[utoipa::path(
    get,
    path = "/assistant-connections",
    operation_id = "auth_assistant_connection_list",
    tag = "auth",
    security(("session" = [])),
    params(ConnectionsQuery),
    responses(
        (status = 200, description = "The active company's connections not revoked, last used first and never used last: the member's own (`view=own`, the default) or every member's (`view=company`, owner only)", body = ConnectionListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "`view=company` without being the owner, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list_connections(
    State(usecases): AssistantState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ConnectionsQuery>,
) -> Result<Json<ConnectionListBody>, UseCaseError> {
    let view = match query.view.unwrap_or_default() {
        ConnectionViewParam::Own => ConnectionView::Own,
        ConnectionViewParam::Company => ConnectionView::Company,
    };
    let response = usecases
        .list_connections
        .handle(
            &actor,
            ListConnectionsRequest {
                view,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(ConnectionListBody {
        data: response.data.iter().map(ConnectionData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    delete,
    path = "/assistant-connections/{id}",
    operation_id = "auth_assistant_connection_remove",
    tag = "auth",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The connection's id")),
    responses(
        (status = 200, description = "The connection, revoked: its tokens stop working at once", body = ConnectionBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Another member's connection without being the owner, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such connection in the company, or it was already revoked (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was revoked at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove_connection(
    State(usecases): AssistantState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ConnectionBody>, UseCaseError> {
    let response = usecases
        .remove_connection
        .handle(&actor, RemoveConnectionRequest { id })
        .await?;
    Ok(Json(ConnectionBody {
        data: ConnectionData::from(&response.data),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_redirect_host_drops_scheme_port_and_path() {
        assert_eq!(
            redirect_host("https://claude.ai/api/mcp/auth_callback"),
            "claude.ai"
        );
        assert_eq!(redirect_host("http://localhost:3118/callback"), "localhost");
    }

    #[test]
    fn the_consent_body_rejects_an_unknown_field() {
        assert!(
            serde_json::from_value::<ConsentBody>(serde_json::json!({
                "company_id": Uuid::now_v7(),
                "scope": "read",
                "redirect_uri": "https://evil.com"
            }))
            .is_err()
        );
    }

    #[test]
    fn an_inactive_introspection_says_only_that() {
        assert_eq!(
            serde_json::to_value(IntrospectionBody::default()).unwrap(),
            serde_json::json!({ "active": false })
        );
    }

    mod flow {
        use std::sync::Arc;

        use axum::Router;
        use axum::body::{Body, to_bytes};
        use axum::http::header::{CONTENT_TYPE, LOCATION};
        use axum::http::{Method, Request};
        use serde_json::{Value, json};
        use shared_kernel::CallerKind;
        use sqlx::PgPool;
        use tower::ServiceExt;

        use super::*;
        use crate::application::gateways::fakes::client_metadata::FakeClientMetadataGateway;
        use crate::application::ports::fakes::assistant_companies::FakeAssistantCompanyDirectory;
        use crate::application::usecases::fixtures::{
            CHALLENGE, CLIENT_ID, REDIRECT_URI, RESOURCE, VERIFIER, assistant_company,
            client_metadata,
        };
        use crate::infra::AssistantSettings;
        use crate::infra::database::testing::migrate;
        use crate::infra::http::assistant_router;

        const SECRET: &str = "an-introspection-secret-of-32-chars!!";

        fn app(pool: &PgPool, user_id: Uuid, company_id: Uuid, enabled: bool) -> Router {
            assistant_router(
                pool.clone(),
                AssistantSettings {
                    issuer: "https://api.example.com/".to_string(),
                    app_url: "https://app.example.com".to_string(),
                    resource: RESOURCE.to_string(),
                    redirect_uris: vec![REDIRECT_URI.to_string()],
                    introspection_secret: SECRET.to_string(),
                },
                Arc::new(FakeAssistantCompanyDirectory::with(
                    user_id,
                    vec![assistant_company(company_id, true, enabled)],
                )),
                Arc::new(FakeClientMetadataGateway::with(vec![client_metadata()])),
            )
            .unwrap()
        }

        async fn send(
            app: &Router,
            caller: CallerKind,
            method: Method,
            uri: &str,
            content_type: &str,
            body: String,
            authorization: Option<&str>,
        ) -> (StatusCode, HeaderMap, Value) {
            let mut request = Request::builder()
                .method(method)
                .uri(uri)
                .header(CONTENT_TYPE, content_type);
            if let Some(value) = authorization {
                request = request.header(AUTHORIZATION, value);
            }
            let mut request = request.body(Body::from(body)).unwrap();
            request.extensions_mut().insert(Caller::new(None, caller));
            let response = app.clone().oneshot(request).await.unwrap();
            let status = response.status();
            let headers = response.headers().clone();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (
                status,
                headers,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            )
        }

        fn form(pairs: &[(&str, &str)]) -> String {
            serde_urlencoded::to_string(pairs).unwrap()
        }

        async fn token(app: &Router, pairs: &[(&str, &str)]) -> (StatusCode, Value) {
            let (status, _, body) = send(
                app,
                CallerKind::Anonymous,
                Method::POST,
                "/oauth/token",
                "application/x-www-form-urlencoded",
                form(pairs),
                None,
            )
            .await;
            (status, body)
        }

        async fn introspect(app: &Router, token: &str, secret: &str) -> (StatusCode, Value) {
            let bearer = format!("Bearer {secret}");
            let (status, _, body) = send(
                app,
                CallerKind::Anonymous,
                Method::POST,
                "/oauth/introspect",
                "application/x-www-form-urlencoded",
                form(&[("token", token)]),
                Some(&bearer),
            )
            .await;
            (status, body)
        }

        async fn authorize(app: &Router) -> Uuid {
            let query = form(&[
                ("response_type", "code"),
                ("client_id", CLIENT_ID),
                ("redirect_uri", REDIRECT_URI),
                ("state", "xyz"),
                ("code_challenge", CHALLENGE),
                ("code_challenge_method", "S256"),
                ("scope", "read"),
                ("resource", RESOURCE),
            ]);
            let (status, headers, _) = send(
                app,
                CallerKind::Anonymous,
                Method::GET,
                &format!("/oauth/authorize?{query}"),
                "text/plain",
                String::new(),
                None,
            )
            .await;
            assert_eq!(status, StatusCode::SEE_OTHER);
            headers[LOCATION]
                .to_str()
                .unwrap()
                .strip_prefix("https://app.example.com/conectar-assistente?request=")
                .unwrap()
                .parse()
                .unwrap()
        }

        #[sqlx::test(migrations = false)]
        async fn connects_refreshes_introspects_and_revokes(pool: PgPool) {
            migrate(&pool).await;
            let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
            let app = app(&pool, user_id, company_id, true);
            let user = CallerKind::User(user_id);

            let (status, _, metadata) = send(
                &app,
                CallerKind::Anonymous,
                Method::GET,
                "/.well-known/oauth-authorization-server",
                "text/plain",
                String::new(),
                None,
            )
            .await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(metadata["issuer"], "https://api.example.com");
            assert_eq!(
                metadata["token_endpoint"],
                "https://api.example.com/oauth/token"
            );
            assert_eq!(metadata["client_id_metadata_document_supported"], true);
            assert_eq!(
                metadata["code_challenge_methods_supported"],
                json!(["S256"])
            );
            assert_eq!(
                metadata["token_endpoint_auth_methods_supported"],
                json!(["none"])
            );

            let request = authorize(&app).await;
            let (status, _, shown) = send(
                &app,
                user,
                Method::GET,
                &format!("/auth/assistant/authorizations/{request}"),
                "text/plain",
                String::new(),
                None,
            )
            .await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(shown["data"]["client"]["name"], "Claude");
            assert_eq!(shown["data"]["client"]["redirect_host"], "claude.ai");
            assert_eq!(shown["data"]["companies"][0]["assistant_enabled"], true);

            let (status, _, allowed) = send(
                &app,
                user,
                Method::POST,
                &format!("/auth/assistant/authorizations/{request}/consent"),
                "application/json",
                json!({ "company_id": company_id, "scope": "read" }).to_string(),
                None,
            )
            .await;
            assert_eq!(status, StatusCode::OK);
            let redirect_to = allowed["data"]["redirect_to"].as_str().unwrap();
            let query = redirect_to.split_once('?').unwrap().1;
            let pairs: Vec<(String, String)> = serde_urlencoded::from_str(query).unwrap();
            let code = &pairs.iter().find(|(name, _)| name == "code").unwrap().1;

            let (status, issued) = token(
                &app,
                &[
                    ("grant_type", "authorization_code"),
                    ("code", code),
                    ("redirect_uri", REDIRECT_URI),
                    ("client_id", CLIENT_ID),
                    ("code_verifier", VERIFIER),
                    ("resource", RESOURCE),
                ],
            )
            .await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(issued["token_type"], "Bearer");
            assert_eq!(issued["scope"], "read");
            let access = issued["access_token"].as_str().unwrap().to_string();
            let refresh = issued["refresh_token"].as_str().unwrap().to_string();

            let (status, active) = introspect(&app, &access, SECRET).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(active["active"], true);
            assert_eq!(active["sub"], json!(user_id));
            assert_eq!(active["company_id"], json!(company_id));
            assert_eq!(active["aud"], RESOURCE);
            assert_eq!(active["scope"], "read");
            assert!(active["connection_id"].is_string());

            let (status, _) =
                introspect(&app, &access, "a-wrong-secret-of-at-least-32-chars").await;
            assert_eq!(status, StatusCode::UNAUTHORIZED);

            let (status, rotated) = token(
                &app,
                &[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", &refresh),
                    ("client_id", CLIENT_ID),
                ],
            )
            .await;
            assert_eq!(status, StatusCode::OK);
            let next_access = rotated["access_token"].as_str().unwrap().to_string();

            let (status, reused) = token(
                &app,
                &[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", &refresh),
                    ("client_id", CLIENT_ID),
                ],
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(reused["error"], "invalid_grant");
            let (_, inactive) = introspect(&app, &next_access, SECRET).await;
            assert_eq!(inactive, json!({ "active": false }));

            let (status, listed, _) = send(
                &app,
                user,
                Method::POST,
                "/oauth/revoke",
                "application/x-www-form-urlencoded",
                form(&[("token", &next_access)]),
                None,
            )
            .await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(listed[axum::http::header::CACHE_CONTROL], "no-store");
        }

        async fn allowed_code(app: &Router, user_id: Uuid, company_id: Uuid) -> String {
            let request = authorize(app).await;
            let (status, _, allowed) = send(
                app,
                CallerKind::User(user_id),
                Method::POST,
                &format!("/auth/assistant/authorizations/{request}/consent"),
                "application/json",
                json!({ "company_id": company_id, "scope": "read" }).to_string(),
                None,
            )
            .await;
            assert_eq!(status, StatusCode::OK);
            let redirect_to = allowed["data"]["redirect_to"].as_str().unwrap();
            let pairs: Vec<(String, String)> =
                serde_urlencoded::from_str(redirect_to.split_once('?').unwrap().1).unwrap();
            let value = |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| key == name)
                    .map(|(_, value)| value.clone())
            };
            assert_eq!(value("state").as_deref(), Some("xyz"));
            assert_eq!(value("iss").as_deref(), Some("https://api.example.com"));
            value("code").unwrap()
        }

        fn code_form(code: &str) -> Vec<(&str, &str)> {
            vec![
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", REDIRECT_URI),
                ("client_id", CLIENT_ID),
                ("code_verifier", VERIFIER),
            ]
        }

        async fn active_connections(pool: &PgPool) -> i64 {
            sqlx::query_scalar(
                "SELECT count(*) FROM auth.assistant_connections WHERE revoked_at IS NULL",
            )
            .fetch_one(pool)
            .await
            .unwrap()
        }

        async fn release_when_two_wait(pool: &PgPool, lock: sqlx::Transaction<'_, sqlx::Postgres>) {
            for attempt in 0.. {
                assert!(
                    attempt < 100_000,
                    "the two requests never waited on the lock"
                );
                let waiting: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM pg_stat_activity
                     WHERE datname = current_database() AND wait_event_type = 'Lock'",
                )
                .fetch_one(pool)
                .await
                .unwrap();
                if waiting >= 2 {
                    break;
                }
                tokio::task::yield_now().await;
            }
            lock.commit().await.unwrap();
        }

        #[sqlx::test(migrations = false)]
        async fn a_refresh_token_used_twice_at_once_revokes_the_connection(pool: PgPool) {
            migrate(&pool).await;
            let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
            let app = app(&pool, user_id, company_id, true);
            let code = allowed_code(&app, user_id, company_id).await;
            let (_, issued) = token(&app, &code_form(&code)).await;
            let refresh = issued["refresh_token"].as_str().unwrap().to_string();
            let refresh_form = [
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh.as_str()),
                ("client_id", CLIENT_ID),
            ];
            let mut lock = pool.begin().await.unwrap();
            sqlx::query("SELECT 1 FROM auth.assistant_tokens WHERE kind = 'refresh' FOR UPDATE")
                .execute(&mut *lock)
                .await
                .unwrap();
            let release = release_when_two_wait(&pool, lock);

            let (first, second, ()) = tokio::join!(
                token(&app, &refresh_form),
                token(&app, &refresh_form),
                release
            );

            let mut statuses = [first.0, second.0];
            statuses.sort();
            assert_eq!(statuses, [StatusCode::OK, StatusCode::BAD_REQUEST]);
            let winner = if first.0 == StatusCode::OK {
                first.1
            } else {
                second.1
            };
            for access in [&issued["access_token"], &winner["access_token"]] {
                let (_, body) = introspect(&app, access.as_str().unwrap(), SECRET).await;
                assert_eq!(body, json!({ "active": false }));
            }
            assert_eq!(active_connections(&pool).await, 0);
        }

        #[sqlx::test(migrations = false)]
        async fn a_code_used_twice_at_once_revokes_the_connection(pool: PgPool) {
            migrate(&pool).await;
            let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
            let app = app(&pool, user_id, company_id, true);
            let code = allowed_code(&app, user_id, company_id).await;
            let form = code_form(&code);
            let mut lock = pool.begin().await.unwrap();
            sqlx::query("SELECT 1 FROM auth.assistant_codes FOR UPDATE")
                .execute(&mut *lock)
                .await
                .unwrap();
            let release = release_when_two_wait(&pool, lock);

            let (first, second, ()) = tokio::join!(token(&app, &form), token(&app, &form), release);

            let mut statuses = [first.0, second.0];
            statuses.sort();
            assert_eq!(statuses, [StatusCode::OK, StatusCode::BAD_REQUEST]);
            assert_eq!(active_connections(&pool).await, 0);
        }

        #[sqlx::test(migrations = false)]
        async fn a_code_used_again_later_revokes_the_connection_and_its_tokens(pool: PgPool) {
            migrate(&pool).await;
            let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
            let app = app(&pool, user_id, company_id, true);
            let code = allowed_code(&app, user_id, company_id).await;
            let (status, issued) = token(&app, &code_form(&code)).await;
            assert_eq!(status, StatusCode::OK);

            let (status, again) = token(&app, &code_form(&code)).await;

            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(again["error"], "invalid_grant");
            let (_, body) =
                introspect(&app, issued["access_token"].as_str().unwrap(), SECRET).await;
            assert_eq!(body, json!({ "active": false }));
            let (status, _) = token(
                &app,
                &[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", issued["refresh_token"].as_str().unwrap()),
                    ("client_id", CLIENT_ID),
                ],
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
        }

        #[sqlx::test(migrations = false)]
        async fn a_company_without_the_assistant_cannot_be_chosen(pool: PgPool) {
            migrate(&pool).await;
            let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
            let app = app(&pool, user_id, company_id, false);
            let request = authorize(&app).await;

            let (status, _, body) = send(
                &app,
                CallerKind::User(user_id),
                Method::POST,
                &format!("/auth/assistant/authorizations/{request}/consent"),
                "application/json",
                json!({ "company_id": company_id, "scope": "read" }).to_string(),
                None,
            )
            .await;

            assert_eq!(status, StatusCode::CONFLICT);
            assert_eq!(body["error"]["code"], "assistant_disabled");
        }

        #[sqlx::test(migrations = false)]
        async fn a_wrong_token_request_answers_an_oauth_error(pool: PgPool) {
            migrate(&pool).await;
            let app = app(&pool, Uuid::now_v7(), Uuid::now_v7(), true);

            let (status, body) = token(&app, &[("grant_type", "password")]).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(body["error"], "invalid_request");

            let (status, body) = token(
                &app,
                &[
                    ("grant_type", "authorization_code"),
                    ("code", "unknown"),
                    ("redirect_uri", REDIRECT_URI),
                    ("client_id", CLIENT_ID),
                    ("code_verifier", VERIFIER),
                ],
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(body["error"], "invalid_grant");
        }

        #[tokio::test]
        async fn a_short_introspection_secret_is_refused_at_startup() {
            let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();

            assert!(
                assistant_router(
                    pool,
                    AssistantSettings {
                        issuer: "https://api.example.com".to_string(),
                        app_url: "https://app.example.com".to_string(),
                        resource: RESOURCE.to_string(),
                        redirect_uris: vec![REDIRECT_URI.to_string()],
                        introspection_secret: "short".to_string(),
                    },
                    Arc::new(FakeAssistantCompanyDirectory::default()),
                    Arc::new(FakeClientMetadataGateway::default()),
                )
                .is_err()
            );
        }
    }
}
