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
use shared_kernel::{Actor, Caller, DomainError, PageMeta, RepositoryError, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::NO_STORE;
use crate::application::repositories::traits::assistant_repository::RETRY_CONFLICT;
use crate::application::usecases::assistant::AssistantPolicy;
use crate::application::usecases::assistant::approval::{
    DecideConfirmationUseCase, GetConfirmationUseCase,
};
use crate::application::usecases::assistant::decide::{
    DecideAuthorizationRequest, DecideAuthorizationUseCase, Decision,
};
use crate::application::usecases::assistant::get_authorization::{
    GetAuthorizationRequest, GetAuthorizationUseCase,
};
use crate::application::usecases::assistant::issue_confirmation::IssueConfirmationUseCase;
use crate::application::usecases::assistant::list_connections::{
    CompanyNames, ConnectionEntry, ConnectionView, ListConnectionsRequest, ListConnectionsUseCase,
};
use crate::application::usecases::assistant::remove_company::{
    RemoveCompanyRequest, RemoveCompanyUseCase,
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
use crate::enterprise::entities::assistant_connection::{AssistantConnection, ConnectionCompany};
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
    pub remove_company: RemoveCompanyUseCase,
    pub issue_confirmation: IssueConfirmationUseCase,
    pub get_confirmation: GetConfirmationUseCase,
    pub decide_confirmation: DecideConfirmationUseCase,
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
        UseCaseError::Repository(RepositoryError::Conflict(reason)) if reason == RETRY_CONFLICT => {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "temporarily_unavailable",
                "Tente de novo em instantes.".to_string(),
            )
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
    #[schema(example = "read full")]
    scope: String,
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
        (status = 400, description = "OAuth error: `invalid_request` (a body over 16 KB included), or `invalid_grant` (a wrong, expired, or used code or refresh token; reusing a spent refresh token revokes the connection)", body = OAuthError),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "OAuth `server_error`", body = OAuthError),
        (status = 503, description = "OAuth `temporarily_unavailable`: the database aborted the transaction (deadlock or serialization failure); nothing was written and the same request may be retried", body = OAuthError),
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
                scope: response.data.scope,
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
        (status = 400, description = "OAuth `invalid_request`: no token, or a body over 16 KB", body = OAuthError),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`)", body = ErrorBody),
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

#[derive(Debug, Serialize, ToSchema)]
pub struct IntrospectionCompany {
    company_id: Uuid,
    #[schema(example = "read")]
    scope: String,
}

#[derive(Debug, Default, Serialize, ToSchema)]
pub struct IntrospectionBody {
    active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Uuid>)]
    sub: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    connection_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    companies: Option<Vec<IntrospectionCompany>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    company_id: Option<Uuid>,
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
        (status = 200, description = "RFC 7662: `active` with the member (`sub`), the connection, its active companies with the scope of each (`companies`), and the audience (`aud`, the MCP server's URL) of a live access token; `company_id` and `scope` at the top only when the connection has exactly one active company; only `active: false` otherwise, also for a connection with no active company. Each call counts as the connection's last use (written at most once a minute)", body = IntrospectionBody,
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
        Some(identity) => {
            let only = match identity.companies.as_slice() {
                [only] => Some((only.company_id, only.scope.clone())),
                _ => None,
            };
            IntrospectionBody {
                active: true,
                sub: Some(identity.user_id),
                connection_id: Some(identity.connection_id),
                companies: Some(
                    identity
                        .companies
                        .into_iter()
                        .map(|company| IntrospectionCompany {
                            company_id: company.company_id,
                            scope: company.scope,
                        })
                        .collect(),
                ),
                company_id: only.as_ref().map(|(company_id, _)| *company_id),
                scope: only.map(|(_, scope)| scope),
                aud: Some(identity.resource),
                client_id: Some(identity.client_id),
                exp: Some(identity.expires_at.timestamp()),
                token_type: Some("Bearer"),
            }
        }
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
pub struct ReplacedCompany {
    company_id: Uuid,
    #[schema(example = "Cerealista Boa Safra")]
    company_name: Option<String>,
    #[schema(example = "read")]
    scope: &'static str,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReplacedConnection {
    companies: Vec<ReplacedCompany>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthorizationData {
    id: Uuid,
    client: AuthorizationClient,
    companies: Vec<AuthorizationCompany>,
    #[schema(example = json!(["read"]))]
    scopes: Vec<&'static str>,
    expires_at: DateTime<Utc>,
    multi_company: bool,
    #[schema(required = true)]
    replaces_connection: Option<ReplacedConnection>,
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
        (status = 200, description = "The pending request: the client, the member's companies with whether the owner enabled the assistant, the scopes asked, whether several companies may be chosen (`multi_company`), and the active companies of the member's connection this consent would replace (same client, redirect, and resource), or null", body = AuthorizationBody),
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
    let replaces_connection = view.replaces.as_ref().map(|connection| ReplacedConnection {
        companies: connection
            .active_companies()
            .map(|company| ReplacedCompany {
                company_id: company.company_id,
                company_name: view.names.get(&company.company_id).cloned(),
                scope: company.scope.as_str(),
            })
            .collect(),
    });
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
            multi_company: view.multi_company,
            replaces_connection,
        },
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConsentCompany {
    company_id: Uuid,
    #[schema(example = "read")]
    scope: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConsentCompanies {
    companies: Vec<ConsentCompany>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum ConsentBody {
    Companies(ConsentCompanies),
    One(ConsentCompany),
}

impl ConsentBody {
    fn companies(self) -> Vec<(Uuid, String)> {
        match self {
            Self::Companies(body) => body.companies,
            Self::One(company) => vec![company],
        }
        .into_iter()
        .map(|company| (company.company_id, company.scope))
        .collect()
    }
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
    request_body(content = ConsentBody, description = "`{ companies: [{ company_id, scope }] }` (1 to 50 distinct companies, each with its own scope; more than one only while `multi_company` is on), or the previous `{ company_id, scope }` as a one-company list"),
    responses(
        (status = 200, description = "Allowed: `redirect_to` is the client's redirect with a one-time code (60 seconds); the frontend only follows it", body = RedirectBody,
            headers(("Cache-Control" = String, description = "`no-store`: the code is never cached"))),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member of one of the companies, or not a user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such request, or it expired or was already decided (`not_found`)", body = ErrorBody),
        (status = 409, description = "The owner has not enabled the assistant in one of the companies (`assistant_disabled`), or the request was decided at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A scope the request did not ask (`invalid`, field `scope`), or no company, more than 50, a repeated one, or more than one while `multi_company` is off (`invalid`, field `companies`)", body = ErrorBody),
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
            companies: body.companies(),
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
pub struct ConnectionCompanyData {
    row_id: Uuid,
    company_id: Uuid,
    #[schema(required = true, example = "Cerealista Boa Safra")]
    company_name: Option<String>,
    #[schema(example = "read")]
    scope: &'static str,
    added_at: DateTime<Utc>,
    #[schema(required = true)]
    last_used_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    removed_at: Option<DateTime<Utc>>,
    #[schema(required = true, example = "owner")]
    removed_reason: Option<&'static str>,
}

impl ConnectionCompanyData {
    fn new(company: &ConnectionCompany, names: &CompanyNames) -> Self {
        Self {
            row_id: company.id,
            company_id: company.company_id,
            company_name: names.get(&company.company_id).cloned(),
            scope: company.scope.as_str(),
            added_at: company.added_at,
            last_used_at: company.last_used_at,
            removed_at: company.removed_at,
            removed_reason: company.removed_reason.map(|reason| reason.as_str()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConnectionData {
    id: Uuid,
    #[schema(example = "Claude")]
    client_name: String,
    user_id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "read")]
    scope: Option<&'static str>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    last_used_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    revoked_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    companies: Option<Vec<ConnectionCompanyData>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    row_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    other_companies: Option<i64>,
}

impl ConnectionData {
    fn own(connection: &AssistantConnection, names: &CompanyNames) -> Self {
        Self {
            id: connection.id,
            client_name: connection.client_name.clone(),
            user_id: connection.user_id,
            scope: connection.shared_scope().map(|scope| scope.as_str()),
            created_at: connection.created_at,
            last_used_at: connection.last_used_at,
            revoked_at: connection.revoked_at,
            companies: Some(
                connection
                    .companies
                    .iter()
                    .map(|company| ConnectionCompanyData::new(company, names))
                    .collect(),
            ),
            row_id: None,
            other_companies: None,
        }
    }

    fn new(entry: &ConnectionEntry, names: &CompanyNames) -> Self {
        let found = match entry {
            ConnectionEntry::Own(connection) => return Self::own(connection, names),
            ConnectionEntry::Company(found) => found,
        };
        let connection = &found.connection;
        let row = connection.companies.first();
        Self {
            id: connection.id,
            client_name: connection.client_name.clone(),
            user_id: connection.user_id,
            scope: row.map(|row| row.scope.as_str()),
            created_at: connection.created_at,
            last_used_at: row.and_then(|row| row.last_used_at),
            revoked_at: connection.revoked_at,
            companies: None,
            row_id: row.map(|row| row.id),
            other_companies: Some(found.other_companies),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConnectionListBody {
    data: Vec<ConnectionData>,
    meta: PageMeta,
    #[schema(example = "https://mcp.example.com/mcp")]
    connector_url: Option<String>,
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
        (status = 200, description = "Connections not revoked, last used first and never used last. `view=own` (the default): every connection of the member, in any company, each with `companies` (every row, removed ones included, with `company_name`, null when the company no longer exists, and `removed_reason`), and the top `scope` only when every active company shares it. `view=company` (owner only): the connections with an active row in the active company, each with only that row's `row_id`, `scope`, and `last_used_at`, and `other_companies`, the count of the connection's other active companies. `connector_url`, in both views, is the public address a member gives Claude to add the connector, or null when there is none", body = ConnectionListBody),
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
        data: response
            .data
            .iter()
            .map(|entry| ConnectionData::new(entry, &response.names))
            .collect(),
        meta: response.meta,
        connector_url: Some(usecases.policy.resource.clone()),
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
        (status = 200, description = "The connection's member (or the assistant on its own connection) revokes it in every company: its tokens stop working at once (the `view=own` shape). The owner of the active company who is not its member removes only his company's row (the `view=company` shape)", body = ConnectionBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Another member's connection without being the owner, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such connection, revoked, not in the active company for an owner, or another connection for the assistant (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was revoked or removed at the same time (`conflict`)", body = ErrorBody),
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
        data: ConnectionData::new(&response.data, &response.names),
    }))
}

#[utoipa::path(
    delete,
    path = "/assistant-connections/{id}/companies/{row_id}",
    operation_id = "auth_assistant_connection_company_remove",
    tag = "auth",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The connection's id"),
        ("row_id" = Uuid, Path, description = "The id of the connection's company row (`companies[].row_id` or `row_id`)"),
    ),
    responses(
        (status = 200, description = "The row removed: the connection's member may remove any active company of his connection (the `view=own` shape); the owner of the active company only that company's row (the `view=company` shape). Removing the last active company revokes the connection", body = ConnectionBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Another member's connection without being the owner, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such connection or active row, a row of another company for an owner, or an assistant caller (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was removed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove_company(
    State(usecases): AssistantState,
    actor: Actor,
    ApiPath((connection_id, row_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<ConnectionBody>, UseCaseError> {
    let response = usecases
        .remove_company
        .handle(
            &actor,
            RemoveCompanyRequest {
                connection_id,
                row_id,
            },
        )
        .await?;
    Ok(Json(ConnectionBody {
        data: ConnectionData::new(&response.data, &response.names),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_aborted_token_transaction_is_temporarily_unavailable_not_a_server_error() {
        let response = oauth_error(UseCaseError::Repository(RepositoryError::Conflict(
            RETRY_CONFLICT.to_string(),
        )));

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["error"], "temporarily_unavailable");
    }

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
                    multi_company: false,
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

        async fn act(app: &Router, actor: Actor, method: Method, uri: &str) -> (StatusCode, Value) {
            let mut request = Request::builder()
                .method(method)
                .uri(uri)
                .body(Body::empty())
                .unwrap();
            request.extensions_mut().insert(actor.caller().clone());
            request.extensions_mut().insert(actor);
            let response = app.clone().oneshot(request).await.unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (
                status,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            )
        }

        async fn connect(app: &Router, user_id: Uuid, companies: Value) -> (Uuid, Value, Value) {
            let user = CallerKind::User(user_id);
            let query = form(&[
                ("response_type", "code"),
                ("client_id", CLIENT_ID),
                ("redirect_uri", REDIRECT_URI),
                ("code_challenge", CHALLENGE),
                ("code_challenge_method", "S256"),
                ("scope", "read full"),
                ("resource", RESOURCE),
            ]);
            let (_, headers, _) = send(
                app,
                CallerKind::Anonymous,
                Method::GET,
                &format!("/oauth/authorize?{query}"),
                "text/plain",
                String::new(),
                None,
            )
            .await;
            let request: Uuid = headers[LOCATION]
                .to_str()
                .unwrap()
                .rsplit_once('=')
                .unwrap()
                .1
                .parse()
                .unwrap();
            let (_, _, shown) = send(
                app,
                user,
                Method::GET,
                &format!("/auth/assistant/authorizations/{request}"),
                "text/plain",
                String::new(),
                None,
            )
            .await;
            let (status, _, allowed) = send(
                app,
                user,
                Method::POST,
                &format!("/auth/assistant/authorizations/{request}/consent"),
                "application/json",
                json!({ "companies": companies }).to_string(),
                None,
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{allowed}");
            let redirect_to = allowed["data"]["redirect_to"].as_str().unwrap();
            let pairs: Vec<(String, String)> =
                serde_urlencoded::from_str(redirect_to.split_once('?').unwrap().1).unwrap();
            let code = &pairs.iter().find(|(name, _)| name == "code").unwrap().1;
            let (status, issued) = token(
                app,
                &[
                    ("grant_type", "authorization_code"),
                    ("code", code),
                    ("redirect_uri", REDIRECT_URI),
                    ("client_id", CLIENT_ID),
                    ("code_verifier", VERIFIER),
                ],
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{issued}");
            (request, shown, issued)
        }

        #[sqlx::test(migrations = false)]
        async fn connects_several_companies_and_shows_each_party_only_its_share(pool: PgPool) {
            migrate(&pool).await;
            let (user_id, farm, merchant) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
            let directory = FakeAssistantCompanyDirectory::with(
                user_id,
                vec![
                    assistant_company(farm, true, true),
                    assistant_company(merchant, false, true),
                ],
            );
            directory.name(farm, "Fazenda Boa Vista");
            directory.name(merchant, "Cerealista Boa Safra");
            let app = assistant_router(
                pool.clone(),
                AssistantSettings {
                    issuer: "https://api.example.com".to_string(),
                    app_url: "https://app.example.com".to_string(),
                    resource: RESOURCE.to_string(),
                    redirect_uris: vec![REDIRECT_URI.to_string()],
                    introspection_secret: SECRET.to_string(),
                    multi_company: true,
                },
                Arc::new(directory),
                Arc::new(FakeClientMetadataGateway::with(vec![client_metadata()])),
            )
            .unwrap();

            let (_, shown, first) = connect(
                &app,
                user_id,
                json!([
                    { "company_id": farm, "scope": "full" },
                    { "company_id": merchant, "scope": "read" },
                ]),
            )
            .await;
            assert_eq!(shown["data"]["multi_company"], true);
            assert_eq!(shown["data"]["replaces_connection"], Value::Null);
            assert_eq!(first["scope"], "read full");
            let access = first["access_token"].as_str().unwrap().to_string();
            let (_, active) = introspect(&app, &access, SECRET).await;
            assert_eq!(
                active["companies"],
                json!([
                    { "company_id": farm, "scope": "full" },
                    { "company_id": merchant, "scope": "read" },
                ])
            );
            assert!(active.get("company_id").is_none());
            assert!(active.get("scope").is_none());

            let owner_of_merchant =
                Actor::user(None, Uuid::now_v7(), merchant, true, Default::default());
            let (status, owner_view) = act(
                &app,
                owner_of_merchant.clone(),
                Method::GET,
                "/assistant-connections?view=company",
            )
            .await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(owner_view["connector_url"], RESOURCE);
            let listed = &owner_view["data"][0];
            assert_eq!(listed["scope"], "read");
            assert_eq!(listed["other_companies"], 1);
            assert!(listed.get("companies").is_none());
            assert!(!owner_view.to_string().contains(&farm.to_string()));

            let member = Actor::user(None, user_id, farm, true, Default::default());
            let (_, own) = act(&app, member.clone(), Method::GET, "/assistant-connections").await;
            assert_eq!(own["connector_url"], RESOURCE);
            for private in [
                "https://api.example.com",
                "https://app.example.com",
                REDIRECT_URI,
                SECRET,
            ] {
                assert!(!own.to_string().contains(private));
            }
            let connection_id = own["data"][0]["id"].as_str().unwrap().to_string();
            assert_eq!(
                own["data"][0]["companies"][0]["company_name"],
                "Fazenda Boa Vista"
            );
            assert!(own["data"][0].get("scope").is_none());
            let merchant_row = listed["row_id"].as_str().unwrap().to_string();

            let (status, removed) = act(
                &app,
                owner_of_merchant,
                Method::DELETE,
                &format!("/assistant-connections/{connection_id}"),
            )
            .await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(removed["data"]["row_id"], merchant_row.as_str());
            assert_eq!(removed["data"]["other_companies"], 1);
            let (_, active) = introspect(&app, &access, SECRET).await;
            assert_eq!(
                active["companies"],
                json!([{ "company_id": farm, "scope": "full" }])
            );
            assert_eq!(active["company_id"], json!(farm));
            assert_eq!(active["scope"], "full");
            let (_, own) = act(&app, member, Method::GET, "/assistant-connections").await;
            assert_eq!(own["data"][0]["companies"][1]["removed_reason"], "owner");
            assert_eq!(own["data"][0]["scope"], "full");

            let (_, shown, second) = connect(
                &app,
                user_id,
                json!([{ "company_id": merchant, "scope": "read" }]),
            )
            .await;
            assert_eq!(
                shown["data"]["replaces_connection"],
                json!({ "companies": [
                    { "company_id": farm, "company_name": "Fazenda Boa Vista", "scope": "full" }
                ] })
            );
            let (_, replaced) = introspect(&app, &access, SECRET).await;
            assert_eq!(replaced, json!({ "active": false }));
            let (_, current) =
                introspect(&app, second["access_token"].as_str().unwrap(), SECRET).await;
            assert_eq!(current["company_id"], json!(merchant));
        }

        #[sqlx::test(migrations = false)]
        async fn a_member_removes_one_company_by_its_row_id(pool: PgPool) {
            migrate(&pool).await;
            let (user_id, farm, merchant) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
            let app = assistant_router(
                pool.clone(),
                AssistantSettings {
                    issuer: "https://api.example.com".to_string(),
                    app_url: "https://app.example.com".to_string(),
                    resource: RESOURCE.to_string(),
                    redirect_uris: vec![REDIRECT_URI.to_string()],
                    introspection_secret: SECRET.to_string(),
                    multi_company: true,
                },
                Arc::new(FakeAssistantCompanyDirectory::with(
                    user_id,
                    vec![
                        assistant_company(farm, true, true),
                        assistant_company(merchant, false, true),
                    ],
                )),
                Arc::new(FakeClientMetadataGateway::with(vec![client_metadata()])),
            )
            .unwrap();
            connect(
                &app,
                user_id,
                json!([
                    { "company_id": farm, "scope": "read" },
                    { "company_id": merchant, "scope": "read" },
                ]),
            )
            .await;
            let member = Actor::user(None, user_id, farm, true, Default::default());
            let (_, own) = act(&app, member.clone(), Method::GET, "/assistant-connections").await;
            let id = own["data"][0]["id"].as_str().unwrap().to_string();
            let row = own["data"][0]["companies"][1]["row_id"]
                .as_str()
                .unwrap()
                .to_string();
            let assistant = member
                .clone()
                .with_assistant_connection(id.parse().unwrap());

            let (refused, _) = act(
                &app,
                assistant,
                Method::DELETE,
                &format!("/assistant-connections/{id}/companies/{row}"),
            )
            .await;
            let (status, removed) = act(
                &app,
                member,
                Method::DELETE,
                &format!("/assistant-connections/{id}/companies/{row}"),
            )
            .await;

            assert_eq!(refused, StatusCode::NOT_FOUND);
            assert_eq!(status, StatusCode::OK);
            assert_eq!(removed["data"]["companies"][1]["removed_reason"], "member");
            assert!(removed["data"]["revoked_at"].is_null());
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

        #[sqlx::test(migrations = false)]
        async fn a_token_and_a_revocation_take_a_body_of_at_most_16_kb(pool: PgPool) {
            migrate(&pool).await;
            let app = app(&pool, Uuid::now_v7(), Uuid::now_v7(), true);

            let (status, body) = token(
                &app,
                &[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", &"a".repeat(16 * 1024)),
                    ("client_id", CLIENT_ID),
                ],
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(body["error"], "invalid_request");

            for (length, expected) in [
                (16 * 1024 - "token=".len(), StatusCode::OK),
                (16 * 1024, StatusCode::BAD_REQUEST),
            ] {
                let (status, _, _) = send(
                    &app,
                    CallerKind::Anonymous,
                    Method::POST,
                    "/oauth/revoke",
                    "application/x-www-form-urlencoded",
                    form(&[("token", &"a".repeat(length))]),
                    None,
                )
                .await;
                assert_eq!(status, expected, "{length}");
            }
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
                        multi_company: false,
                    },
                    Arc::new(FakeAssistantCompanyDirectory::default()),
                    Arc::new(FakeClientMetadataGateway::default()),
                )
                .is_err()
            );
        }
    }
}
