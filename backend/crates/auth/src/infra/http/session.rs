use std::fmt;

use axum::Extension;
use axum::Json;
use axum::extract::State;
use axum::http::header::{self, SET_COOKIE, USER_AGENT};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{AppendHeaders, IntoResponse, Response};
use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Caller, PageMeta, RepositoryError, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{AuthState, ClientIp, CurrentSession, NO_STORE, PageQuery, REDACTED};
use crate::application::usecases::session::list::ListSessionsRequest;
use crate::application::usecases::session::register::RegisterSessionRequest;
use crate::application::usecases::session::remove::RemoveSessionRequest;
use crate::application::usecases::session::remove_all::RemoveAllSessionsRequest;
use crate::enterprise::entities::session::{LIFETIME, Session};
use crate::enterprise::value_objects::secret::Secret;

const COOKIE: &str = "session";
const COOKIE_ATTRIBUTES: &str = "HttpOnly; Secure; SameSite=Lax; Path=/";
const DEVICE_COOKIE: &str = "device";
const DEVICE_COOKIE_ATTRIBUTES: &str = "HttpOnly; Secure; SameSite=Lax; Path=/auth";
const DEVICE_COOKIE_LIFETIME: TimeDelta = TimeDelta::days(60);

#[derive(Deserialize, ToSchema)]
pub struct RegisterSessionBody {
    #[schema(example = "ana@example.com")]
    contact: String,
    #[schema(example = "012345")]
    code: String,
}

impl fmt::Debug for RegisterSessionBody {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RegisterSessionBody")
            .field("code", &REDACTED)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SessionData {
    id: Uuid,
    #[schema(required = true, example = "203.0.113.7")]
    ip: Option<String>,
    #[schema(required = true, example = "Mozilla/5.0")]
    user_agent: Option<String>,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    #[schema(required = true)]
    ended_at: Option<DateTime<Utc>>,
    current: bool,
}

impl SessionData {
    fn new(session: &Session, current: Option<Uuid>) -> Self {
        Self {
            id: session.id(),
            ip: session.ip().map(str::to_string),
            user_agent: session.user_agent().map(str::to_string),
            created_at: session.created_at(),
            expires_at: session.expires_at(),
            ended_at: session.ended_at(),
            current: current == Some(session.id()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SessionBody {
    data: SessionData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SessionListBody {
    data: Vec<SessionData>,
    meta: PageMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EndedSessionsBody {
    data: Vec<SessionData>,
}

fn cookie(value: String) -> Result<HeaderValue, UseCaseError> {
    HeaderValue::try_from(value)
        .map_err(|error| UseCaseError::Repository(RepositoryError::Unexpected(Box::new(error))))
}

fn session_cookie(token: &Secret) -> Result<HeaderValue, UseCaseError> {
    cookie(format!(
        "{COOKIE}={}; {COOKIE_ATTRIBUTES}; Max-Age={}",
        token.as_str(),
        LIFETIME.num_seconds()
    ))
}

fn device_cookie(device: &Secret) -> Result<HeaderValue, UseCaseError> {
    cookie(format!(
        "{DEVICE_COOKIE}={}; {DEVICE_COOKIE_ATTRIBUTES}; Max-Age={}",
        device.as_str(),
        DEVICE_COOKIE_LIFETIME.num_seconds()
    ))
}

pub(super) fn device_of(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.split_once('='))
        .find(|(name, _)| name.trim() == DEVICE_COOKIE)
        .map(|(_, device)| device.trim().to_string())
}

fn cleared_cookie() -> Result<HeaderValue, UseCaseError> {
    cookie(format!("{COOKIE}=; {COOKIE_ATTRIBUTES}; Max-Age=0"))
}

fn current_of(current: Option<Extension<CurrentSession>>) -> Option<Uuid> {
    current.map(|Extension(CurrentSession(id))| id)
}

#[utoipa::path(
    post,
    path = "/auth/sessions",
    operation_id = "auth_session_register",
    tag = "auth",
    request_body(
        content = RegisterSessionBody,
        description = "The contact the user typed to ask for the code, or the other one of the same user, and the 6-digit code"
    ),
    responses(
        (status = 201, description = "The session, logged in; a sign-up code also confirms the account", body = SessionBody,
            headers(
                ("Set-Cookie" = String, description = "Two headers: `session=<token>; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=2592000`, and `device=<43 characters>; HttpOnly; Secure; SameSite=Lax; Path=/auth; Max-Age=5184000`, which only recognizes this browser at its next logins"),
                ("Cache-Control" = String, description = "`no-store`: the session token is never kept by a cache"),
                ("Pragma" = String, description = "`no-cache`")
            )),
        (status = 400, description = "Malformed request (`bad_request`)", body = ErrorBody),
        (status = 401, description = "A `session` cookie or a key that does not authenticate (`unauthenticated`); a stale cookie is also cleared", body = ErrorBody),
        (status = 403, description = "Sent with the `session` cookie from an `Origin` that is not allowed (`forbidden`)", body = ErrorBody),
        (status = 422, description = "A wrong, expired, or used code, a contact without an account, or an account with 20 wrong tries in 24 hours (`invalid_code`, the same answer for all of them), or a contact that is not an e-mail or a phone (`invalid`, with `field`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): AuthState,
    caller: Caller,
    client_ip: Option<Extension<ClientIp>>,
    headers: HeaderMap,
    ApiJson(body): ApiJson<RegisterSessionBody>,
) -> Result<Response, UseCaseError> {
    let response = usecases
        .register_session
        .handle(
            &caller,
            RegisterSessionRequest {
                contact: body.contact,
                code: body.code,
                ip: client_ip.map(|Extension(ClientIp(ip))| ip.to_string()),
                user_agent: headers
                    .get(USER_AGENT)
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_string),
                device: device_of(&headers),
            },
        )
        .await?;

    let body = SessionBody {
        data: SessionData::new(&response.data, Some(response.data.id())),
    };
    Ok((
        StatusCode::CREATED,
        AppendHeaders([
            (SET_COOKIE, session_cookie(&response.token)?),
            (SET_COOKIE, device_cookie(&response.device)?),
        ]),
        NO_STORE,
        Json(body),
    )
        .into_response())
}

#[utoipa::path(
    get,
    path = "/auth/sessions",
    operation_id = "auth_session_list",
    tag = "auth",
    security(("session" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "The user's sessions not ended and not expired, newest first; `current` marks the one of this request", body = SessionListBody),
        (status = 400, description = "Malformed query (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): AuthState,
    caller: Caller,
    current: Option<Extension<CurrentSession>>,
    ApiQuery(query): ApiQuery<PageQuery>,
) -> Result<Json<SessionListBody>, UseCaseError> {
    let response = usecases
        .list_sessions
        .handle(
            &caller,
            ListSessionsRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    let current = current_of(current);

    Ok(Json(SessionListBody {
        data: response
            .data
            .iter()
            .map(|session| SessionData::new(session, current))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    delete,
    path = "/auth/sessions/current",
    operation_id = "auth_session_remove_current",
    tag = "auth",
    security(("session" = [])),
    responses(
        (status = 200, description = "The session of this request, ended (logout); the cookie is cleared", body = SessionBody,
            headers(("Set-Cookie" = String, description = "`session=; ...; Max-Age=0`"))),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`), or the `Origin` is not allowed (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The session is no longer active (`not_found`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove_current(
    State(usecases): AuthState,
    caller: Caller,
    current: Option<Extension<CurrentSession>>,
) -> Result<Response, UseCaseError> {
    caller.require_user()?;
    let id = current_of(current).ok_or(UseCaseError::Unauthenticated)?;
    let response = usecases
        .remove_session
        .handle(&caller, RemoveSessionRequest { id })
        .await?;

    Ok((
        [(SET_COOKIE, cleared_cookie()?)],
        Json(SessionBody {
            data: SessionData::new(&response.data, Some(id)),
        }),
    )
        .into_response())
}

#[utoipa::path(
    delete,
    path = "/auth/sessions/{id}",
    operation_id = "auth_session_remove",
    tag = "auth",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The session's id")),
    responses(
        (status = 200, description = "The session, ended; when it is the session of this request, the cookie is also cleared", body = SessionBody),
        (status = 400, description = "Malformed id (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`), or the `Origin` is not allowed (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No active session of the user with this id (`not_found`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): AuthState,
    caller: Caller,
    current: Option<Extension<CurrentSession>>,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Response, UseCaseError> {
    let response = usecases
        .remove_session
        .handle(&caller, RemoveSessionRequest { id })
        .await?;
    let current = current_of(current);
    let body = Json(SessionBody {
        data: SessionData::new(&response.data, current),
    });

    if current == Some(id) {
        Ok(([(SET_COOKIE, cleared_cookie()?)], body).into_response())
    } else {
        Ok(body.into_response())
    }
}

#[utoipa::path(
    delete,
    path = "/auth/sessions",
    operation_id = "auth_session_remove_all",
    tag = "auth",
    security(("session" = [])),
    responses(
        (status = 200, description = "Every session of the user that was active, ended, the one of this request included (\"sair de todos os dispositivos\"); the cookie is cleared", body = EndedSessionsBody,
            headers(("Set-Cookie" = String, description = "`session=; ...; Max-Age=0`"))),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`), or the `Origin` is not allowed (`forbidden`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove_all(
    State(usecases): AuthState,
    caller: Caller,
    current: Option<Extension<CurrentSession>>,
) -> Result<Response, UseCaseError> {
    let response = usecases
        .remove_all_sessions
        .handle(&caller, RemoveAllSessionsRequest)
        .await?;
    let current = current_of(current);

    Ok((
        [(SET_COOKIE, cleared_cookie()?)],
        Json(EndedSessionsBody {
            data: response
                .data
                .iter()
                .map(|session| SessionData::new(session, current))
                .collect(),
        }),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_login_body_never_shows_the_code_or_the_contact_in_debug() {
        let body: RegisterSessionBody = serde_json::from_value(
            serde_json::json!({ "contact": "ana@example.com", "code": "012345" }),
        )
        .unwrap();

        let text = format!("{body:?}");

        assert!(!text.contains("012345"), "{text}");
        assert!(!text.contains("ana@example.com"), "{text}");
        assert!(text.contains("[redacted]"), "{text}");
    }
}
