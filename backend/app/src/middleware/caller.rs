use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use shared_kernel::http::{ActorUse, CompanyRejection};
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, Caller, CallerKind, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::middleware::audit::{RecordSlot, RecordedCompany};
use crate::middleware::authentication::Identity;
use crate::middleware::client_ip;
use crate::middleware::company_kind::ActiveCompanyKind;
use crate::middleware::request_id::RequestId;

const COMPANY_HEADER: &str = "x-company-id";
const CLOSED_TO_ASSISTANT: &[&str] = &[
    "health",
    ".well-known",
    "oauth",
    "auth",
    "assistant-connections",
    "integration-keys",
    "change-records",
    "request-records",
    "company-exports",
    "members",
    "employees",
    "employee-payments",
    "time-punches",
    "time-sheets",
    "fiscal-profile",
];

#[derive(Clone)]
pub struct Identify {
    pool: PgPool,
}

impl Identify {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

enum ActiveCompany {
    None,
    Resolved(Actor, CompanyKind),
    Rejected(CompanyRejection),
}

enum Rejection {
    KeyWithoutCompany,
    AssistantRevoked,
    Repository(RepositoryError),
}

impl From<RepositoryError> for Rejection {
    fn from(error: RepositoryError) -> Self {
        Rejection::Repository(error)
    }
}

impl IntoResponse for Rejection {
    fn into_response(self) -> Response {
        match self {
            Rejection::KeyWithoutCompany | Rejection::AssistantRevoked => {
                UseCaseError::Unauthenticated.into_response()
            }
            Rejection::Repository(error) => UseCaseError::Repository(error).into_response(),
        }
    }
}

pub async fn identify(State(state): State<Identify>, mut request: Request, next: Next) -> Response {
    let request_id = request.extensions().get::<RequestId>().map(|id| id.0);
    let identity = request
        .extensions()
        .get::<Identity>()
        .cloned()
        .unwrap_or(Identity::Anonymous);
    let caller = match &identity {
        Identity::Assistant { connection_id, .. } => {
            Caller::new(request_id, caller_kind(&identity))
                .with_assistant_connection(*connection_id)
        }
        _ => Caller::new(request_id, caller_kind(&identity)),
    };
    let slot = request.extensions().get::<RecordSlot>().cloned();
    let record = |company: RecordedCompany| {
        if let Some(slot) = &slot {
            slot.fill(&caller, company);
        }
    };
    if let Identity::Integration { company_id, .. } | Identity::Assistant { company_id, .. } =
        &identity
    {
        record(RecordedCompany::Always(*company_id));
    }

    if matches!(identity, Identity::Assistant { .. })
        && (!matches!(*request.method(), Method::GET | Method::HEAD)
            || is_closed_to_assistant(request.uri().path()))
    {
        let mut response = UseCaseError::Forbidden("assistant").into_response();
        response.extensions_mut().insert(caller);
        return response;
    }

    if let Some(ip) = client_ip::of(&request) {
        request.extensions_mut().insert(auth::ClientIp(ip));
    }
    if let Identity::User { session_id, .. } = identity {
        request
            .extensions_mut()
            .insert(auth::CurrentSession(session_id));
    }

    let actor = match active_company(&state.pool, request_id, &identity, request.headers()).await {
        Ok(actor) => actor,
        Err(rejection) => {
            record(RecordedCompany::None);
            let mut response = rejection.into_response();
            response.extensions_mut().insert(caller);
            return response;
        }
    };

    request.extensions_mut().insert(caller.clone());
    let actor = match actor {
        ActiveCompany::None => {
            record(RecordedCompany::None);
            None
        }
        ActiveCompany::Rejected(rejection) => {
            record(RecordedCompany::None);
            request.extensions_mut().insert(rejection);
            None
        }
        ActiveCompany::Resolved(actor, kind) => {
            let actor_use = ActorUse::default();
            record(RecordedCompany::WhenUsed(
                actor.company_id(),
                actor_use.clone(),
            ));
            request.extensions_mut().insert(actor.clone());
            request.extensions_mut().insert(actor_use.clone());
            request.extensions_mut().insert(ActiveCompanyKind(kind));
            Some((actor, actor_use))
        }
    };

    let mut response = next.run(request).await;
    response.extensions_mut().insert(caller);
    if let Some((actor, actor_use)) = actor
        && actor_use.is_used()
    {
        response.extensions_mut().insert(actor);
    }
    response
}

pub fn is_closed_to_assistant(path: &str) -> bool {
    let segments: Vec<&str> = path.split('/').skip(1).collect();
    match segments.as_slice() {
        ["companies", ..] | ["permissions", ..] | ["purchase-requests", "person-names", ..] => true,
        ["me", _, ..] => true,
        ["invoices", _, "pdf" | "xml", ..] => true,
        ["partners", _, "payment-accounts", ..] => true,
        ["observations", _, "attachments", ..] => true,
        [root, ..] => CLOSED_TO_ASSISTANT.contains(root),
        [] => false,
    }
}

fn caller_kind(identity: &Identity) -> CallerKind {
    match identity {
        Identity::Anonymous => CallerKind::Anonymous,
        Identity::User { user_id, .. } | Identity::Assistant { user_id, .. } => {
            CallerKind::User(*user_id)
        }
        Identity::Integration { key_id, .. } => CallerKind::Integration(*key_id),
    }
}

async fn active_company(
    pool: &PgPool,
    request_id: Option<Uuid>,
    identity: &Identity,
    headers: &HeaderMap,
) -> Result<ActiveCompany, Rejection> {
    match identity {
        Identity::Anonymous => Ok(ActiveCompany::None),
        Identity::User { user_id, .. } => {
            let company_id = match company_header(headers) {
                Ok(Some(company_id)) => company_id,
                Ok(None) => return Ok(ActiveCompany::None),
                Err(rejection) => return Ok(ActiveCompany::Rejected(rejection)),
            };
            Ok(
                match party::find_membership(pool, company_id, *user_id).await? {
                    Some(membership) => ActiveCompany::Resolved(
                        Actor::user(
                            request_id,
                            *user_id,
                            company_id,
                            membership.owner,
                            membership.permissions,
                        ),
                        membership.company_kind,
                    ),
                    None => ActiveCompany::Rejected(CompanyRejection::NotAMember),
                },
            )
        }
        Identity::Integration {
            key_id,
            company_id,
            permissions,
        } => {
            let company = party::find_companies(pool, &[*company_id])
                .await?
                .into_iter()
                .next()
                .ok_or(Rejection::KeyWithoutCompany)?;
            Ok(ActiveCompany::Resolved(
                Actor::integration(request_id, *key_id, *company_id, permissions.clone()),
                company.kind,
            ))
        }
        Identity::Assistant {
            user_id,
            company_id,
            connection_id,
            permissions,
        } => {
            let Some(membership) = party::find_membership(pool, *company_id, *user_id).await?
            else {
                revoke(pool, request_id, *company_id, *connection_id).await;
                return Err(Rejection::AssistantRevoked);
            };
            let enabled = party::find_assistant_companies(pool, *user_id)
                .await?
                .iter()
                .any(|company| company.company_id == *company_id && company.assistant_enabled);
            if !enabled {
                return Err(Rejection::AssistantRevoked);
            }
            let permissions = if membership.owner {
                permissions.clone()
            } else {
                membership
                    .permissions
                    .intersection(permissions)
                    .cloned()
                    .collect()
            };
            Ok(ActiveCompany::Resolved(
                Actor::user(request_id, *user_id, *company_id, false, permissions)
                    .with_assistant_connection(*connection_id),
                membership.company_kind,
            ))
        }
    }
}

async fn revoke(pool: &PgPool, request_id: Option<Uuid>, company_id: Uuid, connection_id: Uuid) {
    if let Err(error) =
        auth::revoke_assistant_connection(pool.clone(), request_id, company_id, connection_id).await
    {
        tracing::error!(%connection_id, %error, "assistant connection not revoked");
    }
}

fn company_header(headers: &HeaderMap) -> Result<Option<Uuid>, CompanyRejection> {
    headers
        .get(COMPANY_HEADER)
        .map(|value| {
            value
                .to_str()
                .ok()
                .and_then(|value| Uuid::try_parse(value.trim()).ok())
                .ok_or(CompanyRejection::MalformedHeader)
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn headers(value: Option<&str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Some(value) = value {
            headers.insert(COMPANY_HEADER, HeaderValue::from_str(value).unwrap());
        }
        headers
    }

    #[test]
    fn the_assistant_reaches_module_reads_but_not_accounts_audit_exports_or_employees() {
        for path in [
            "/companies",
            "/permissions",
            "/purchase-requests/person-names",
            "/me/contact-changes",
            "/auth/sessions",
            "/auth/assistant/authorizations/x",
            "/assistant-connections",
            "/integration-keys/x",
            "/change-records",
            "/request-records/x",
            "/company-exports",
            "/company-exports/x/download",
            "/members/x",
            "/employees/me/time-sheets/2026-10",
            "/employee-payments/summary",
            "/time-punches",
            "/time-sheets/day",
            "/fiscal-profile",
            "/invoices/x/pdf",
            "/invoices/x/xml",
            "/partners/x/payment-accounts/y",
            "/observations/x/attachments/y/preview",
            "/health",
            "/.well-known/oauth-authorization-server",
            "/oauth/authorize",
        ] {
            assert!(is_closed_to_assistant(path), "{path}");
        }
        for path in [
            "/me",
            "/company",
            "/partners",
            "/partners/x",
            "/invoices/x",
            "/observations/x",
            "/purchase-requests",
            "/assistant/employees",
            "/titles",
            "/field-costs",
        ] {
            assert!(!is_closed_to_assistant(path), "{path}");
        }
    }

    #[test]
    fn reads_the_company_header_as_a_uuid() {
        let id = Uuid::now_v7();

        assert!(matches!(
            company_header(&headers(Some(&id.to_string()))),
            Ok(Some(found)) if found == id
        ));
        assert!(matches!(company_header(&headers(None)), Ok(None)));
    }

    #[test]
    fn a_company_header_that_is_not_a_uuid_is_rejected() {
        for value in ["", "42", "not-a-uuid"] {
            assert!(
                matches!(
                    company_header(&headers(Some(value))),
                    Err(CompanyRejection::MalformedHeader)
                ),
                "{value}"
            );
        }
    }

    #[test]
    fn the_caller_kind_follows_the_identity() {
        let (user_id, key_id) = (Uuid::now_v7(), Uuid::now_v7());

        assert_eq!(caller_kind(&Identity::Anonymous), CallerKind::Anonymous);
        assert_eq!(
            caller_kind(&Identity::User {
                user_id,
                session_id: Uuid::now_v7()
            }),
            CallerKind::User(user_id)
        );
        assert_eq!(
            caller_kind(&Identity::Integration {
                key_id,
                company_id: Uuid::now_v7(),
                permissions: Default::default(),
            }),
            CallerKind::Integration(key_id)
        );
    }
}
