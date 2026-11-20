mod audit;
mod authentication;
mod caller;
mod client;
mod company_kind;
mod cors;
mod csrf;
mod rate_limit;
mod request_id;

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use shared_kernel::http::{ErrorBody, ErrorDetail};
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{RepositoryError, UseCaseError};
use uuid::Uuid;

pub use audit::{AuditSink, PgAuditSink};
pub use authentication::Identity;
pub use client::ClientAddress;
pub use company_kind::restrict_to_kinds;
pub use rate_limit::RateLimiter;
pub use request_id::RequestId;

use crate::config::{ClientIpHeader, Config};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveCompanyKind(pub CompanyKind);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionIdentity {
    pub session_id: Uuid,
    pub user_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyIdentity {
    pub key_id: Uuid,
    pub company_id: Uuid,
    pub permissions: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberAccess {
    pub owner: bool,
    pub permissions: BTreeSet<String>,
    pub kind: CompanyKind,
}

#[async_trait]
pub trait Authenticator: Send + Sync {
    async fn session(&self, token: &str) -> Result<Option<SessionIdentity>, RepositoryError>;
    async fn key(&self, key: &str) -> Result<Option<KeyIdentity>, RepositoryError>;
}

#[async_trait]
pub trait CompanyAccess: Send + Sync {
    async fn membership(
        &self,
        company_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<MemberAccess>, RepositoryError>;
    async fn kind(&self, company_id: Uuid) -> Result<Option<CompanyKind>, RepositoryError>;
}

#[derive(Clone)]
pub struct Middleware {
    pub audit: Arc<dyn AuditSink>,
    pub limiter: Arc<RateLimiter>,
    pub authenticator: Arc<dyn Authenticator>,
    pub companies: Arc<dyn CompanyAccess>,
    pub expired_session_cookie: axum::http::HeaderValue,
    pub allowed_origins: Arc<[axum::http::HeaderValue]>,
    pub client_ip_header: ClientIpHeader,
}

impl Middleware {
    pub fn new(
        config: &Config,
        audit: Arc<dyn AuditSink>,
        authenticator: Arc<dyn Authenticator>,
        companies: Arc<dyn CompanyAccess>,
        expired_session_cookie: axum::http::HeaderValue,
    ) -> Self {
        Self {
            audit,
            limiter: Arc::new(RateLimiter::per_minute(20)),
            authenticator,
            companies,
            expired_session_cookie,
            allowed_origins: config.allowed_origins.clone().into(),
            client_ip_header: config.client_ip_header,
        }
    }

    pub fn apply(self, router: axum::Router) -> axum::Router {
        use axum::middleware::{from_fn, from_fn_with_state};
        use tower::ServiceBuilder;

        router.layer(
            ServiceBuilder::new()
                .layer(from_fn(request_id::assign))
                .layer(from_fn_with_state(
                    audit::AuditState {
                        sink: self.audit.clone(),
                        client_ip_header: self.client_ip_header,
                    },
                    audit::record,
                ))
                .layer(cors::layer(&self.allowed_origins))
                .layer(from_fn_with_state(self.limiter.clone(), rate_limit::limit))
                .layer(from_fn_with_state(
                    authentication::AuthenticationState {
                        authenticator: self.authenticator.clone(),
                        companies: self.companies.clone(),
                        expired_session_cookie: self.expired_session_cookie.clone(),
                    },
                    authentication::authenticate,
                ))
                .layer(from_fn_with_state(
                    self.allowed_origins.clone(),
                    csrf::check,
                ))
                .layer(from_fn_with_state(self.companies.clone(), caller::resolve)),
        )
    }
}

pub fn error_response(status: StatusCode, code: &str, message: &str) -> Response {
    let body = ErrorBody {
        error: ErrorDetail {
            code: code.to_string(),
            message: message.to_string(),
            field: None,
        },
    };
    (status, Json(body)).into_response()
}

pub fn bad_request() -> Response {
    error_response(
        StatusCode::BAD_REQUEST,
        "bad_request",
        "Requisição inválida.",
    )
}

pub fn not_found() -> Response {
    UseCaseError::NotFound("route").into_response()
}

pub fn internal(error: RepositoryError) -> Response {
    UseCaseError::Repository(error).into_response()
}
