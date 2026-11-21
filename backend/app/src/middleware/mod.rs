mod audit;
mod authentication;
mod caller;
mod client;
mod company_kind;
mod cors;
mod csrf;
mod rate_limit;
mod request_id;
mod sources;

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use shared_kernel::http::{ErrorBody, ErrorDetail, INTERNAL_MESSAGE};
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{RepositoryError, UseCaseError};
use uuid::Uuid;

pub use audit::{AuditSink, PgAuditSink};
pub use company_kind::restrict_to_kinds;
pub use rate_limit::RateLimiter;
pub use sources::{AuthAuthenticator, PartyCompanyAccess};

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
                .layer(from_fn_with_state(self.companies.clone(), caller::resolve))
                .layer(catch_panic()),
        )
    }
}

type PanicHandler = fn(Box<dyn std::any::Any + Send + 'static>) -> Response;

pub fn catch_panic() -> tower_http::catch_panic::CatchPanicLayer<PanicHandler> {
    tower_http::catch_panic::CatchPanicLayer::custom(panic_response as PanicHandler)
}

fn panic_response(_: Box<dyn std::any::Any + Send + 'static>) -> Response {
    tracing::error!("a request handler panicked");
    error_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        INTERNAL_MESSAGE,
    )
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

pub fn method_not_allowed() -> Response {
    error_response(
        StatusCode::METHOD_NOT_ALLOWED,
        "method_not_allowed",
        "Requisição inválida.",
    )
}

pub fn internal(error: RepositoryError) -> Response {
    UseCaseError::Repository(error).into_response()
}

#[cfg(test)]
mod panic_tests {
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::extract::Request;
    use axum::routing::get;
    use tower::ServiceExt;

    use super::*;

    async fn boom() -> &'static str {
        panic!("secret-payload-123")
    }

    #[tokio::test]
    async fn a_panic_answers_500_with_the_standard_error_body() {
        let router = Router::new().route("/boom", get(boom)).layer(catch_panic());

        let response = router
            .oneshot(Request::get("/boom").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "error": { "code": "internal", "message": "Erro interno. Tente novamente." }
            })
        );
        assert!(!String::from_utf8_lossy(&body).contains("secret-payload-123"));
    }
}

#[cfg(test)]
mod qa_tests {
    use std::sync::Mutex;

    use axum::Router;
    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::HeaderValue;
    use axum::routing::{get, post};
    use shared_kernel::events::{EventEnvelope, RequestHandled};
    use shared_kernel::{Actor, CallerKind};
    use tower::ServiceExt;

    use super::authentication::tests::{FakeAuthenticator, FakeCompanies};
    use super::*;

    const ORIGIN: &str = "https://app.example.com";
    const IP: &str = "198.51.100.9";

    #[derive(Default)]
    struct Sink {
        events: Mutex<Vec<EventEnvelope>>,
    }

    #[async_trait]
    impl AuditSink for Sink {
        async fn record(&self, event: EventEnvelope) -> Result<(), RepositoryError> {
            self.events.lock().unwrap().push(event);
            Ok(())
        }
    }

    impl Sink {
        fn last(&self) -> RequestHandled {
            self.events
                .lock()
                .unwrap()
                .last()
                .unwrap()
                .decode()
                .unwrap()
        }

        fn count(&self) -> usize {
            self.events.lock().unwrap().len()
        }
    }

    struct Fixture {
        user_id: Uuid,
        company_id: Uuid,
        grain_company_id: Uuid,
        sink: Arc<Sink>,
        app: Router,
    }

    fn member(kind: CompanyKind) -> MemberAccess {
        MemberAccess {
            owner: false,
            permissions: BTreeSet::from(["partner:read".to_string()]),
            kind,
        }
    }

    fn fixture() -> Fixture {
        let user_id = Uuid::now_v7();
        let company_id = Uuid::now_v7();
        let grain_company_id = Uuid::now_v7();
        let sink = Arc::new(Sink::default());
        let authenticator = FakeAuthenticator {
            sessions: vec![(
                "good".to_string(),
                SessionIdentity {
                    session_id: Uuid::now_v7(),
                    user_id,
                },
            )],
            ..FakeAuthenticator::default()
        };
        let companies = FakeCompanies {
            members: vec![
                (company_id, user_id, member(CompanyKind::Farm)),
                (
                    grain_company_id,
                    user_id,
                    member(CompanyKind::GrainMerchant),
                ),
            ],
            ..FakeCompanies::default()
        };
        let actor_handler = |request: Request| async move {
            let actor = request.extensions().get::<Actor>().cloned();
            format!("{:?}", actor.map(|actor| actor.company_id()))
        };
        let farm_only = restrict_to_kinds(
            Router::new().route("/farm", get(actor_handler)),
            &[CompanyKind::Farm],
        );
        let routes = Router::new()
            .route("/partners", get(actor_handler).post(actor_handler))
            .route("/auth/login", post(|| async { "ok" }))
            .route("/users", post(|| async { "ok" }).get(|| async { "ok" }))
            .merge(farm_only)
            .method_not_allowed_fallback(|| async { method_not_allowed() })
            .fallback(|| async { not_found() });
        let middleware = Middleware {
            audit: sink.clone(),
            limiter: Arc::new(RateLimiter::per_minute(20)),
            authenticator: Arc::new(authenticator),
            companies: Arc::new(companies),
            expired_session_cookie: HeaderValue::from_static("session=; Max-Age=0"),
            allowed_origins: vec![HeaderValue::from_static(ORIGIN)].into(),
            client_ip_header: ClientIpHeader::XForwardedFor,
        };
        Fixture {
            user_id,
            company_id,
            grain_company_id,
            sink,
            app: middleware.apply(routes),
        }
    }

    fn request(method: &str, uri: &str) -> axum::http::request::Builder {
        axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header("x-forwarded-for", IP)
    }

    async fn send(app: &Router, request: axum::http::request::Builder) -> Response {
        app.clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    async fn error_code(response: Response) -> String {
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        value["error"]["code"].as_str().unwrap().to_string()
    }

    #[tokio::test]
    async fn a_stale_cookie_is_rejected_audited_as_anonymous_and_cleared() {
        let fixture = fixture();

        let response = send(
            &fixture.app,
            request("GET", "/partners").header("cookie", "session=stale"),
        )
        .await;

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(response.headers().contains_key("x-request-id"));
        assert_eq!(response.headers()["set-cookie"], "session=; Max-Age=0");
        assert_eq!(error_code(response).await, "unauthenticated");
        let event = fixture.sink.last();
        assert_eq!(event.status, 401);
        assert_eq!(event.actor, CallerKind::Anonymous);
        assert_eq!(event.route, "/partners");
        assert_eq!(event.ip.as_deref(), Some(IP));
    }

    #[tokio::test]
    async fn the_21st_auth_request_in_a_minute_gets_429_and_is_audited() {
        let fixture = fixture();
        for _ in 0..20 {
            let response = send(&fixture.app, request("POST", "/auth/login")).await;
            assert_eq!(response.status(), StatusCode::OK);
        }

        let response = send(&fixture.app, request("POST", "/auth/login")).await;

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(error_code(response).await, "too_many_requests");
        assert_eq!(fixture.sink.count(), 21);
        assert_eq!(fixture.sink.last().status, 429);
    }

    #[tokio::test]
    async fn sign_up_shares_the_limit_but_reading_users_does_not() {
        let fixture = fixture();
        for _ in 0..20 {
            send(&fixture.app, request("POST", "/users")).await;
        }

        let read = send(&fixture.app, request("GET", "/users")).await;
        let sign_up = send(&fixture.app, request("POST", "/users")).await;
        let login = send(&fixture.app, request("POST", "/auth/login")).await;

        assert_eq!(read.status(), StatusCode::OK);
        assert_eq!(sign_up.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(login.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn a_cookie_write_without_origin_gets_403_and_is_audited() {
        let fixture = fixture();

        let response = send(
            &fixture.app,
            request("POST", "/partners").header("cookie", "session=good"),
        )
        .await;

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(error_code(response).await, "forbidden");
        assert_eq!(fixture.sink.last().status, 403);
    }

    #[tokio::test]
    async fn a_cookie_write_from_the_allowed_origin_reaches_the_handler_with_cors_headers() {
        let fixture = fixture();

        let response = send(
            &fixture.app,
            request("POST", "/partners")
                .header("cookie", "session=good")
                .header("origin", ORIGIN),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["access-control-allow-origin"], ORIGIN);
        assert_eq!(
            response.headers()["access-control-allow-credentials"],
            "true"
        );
        assert_eq!(fixture.sink.last().actor, CallerKind::User(fixture.user_id));
    }

    #[tokio::test]
    async fn a_member_request_is_audited_with_the_user_and_the_company() {
        let fixture = fixture();

        let response = send(
            &fixture.app,
            request("GET", "/partners?search=ana")
                .header("cookie", "session=good")
                .header("x-company-id", fixture.company_id.to_string()),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        let event = fixture.sink.last();
        assert_eq!(event.actor, CallerKind::User(fixture.user_id));
        assert_eq!(event.company_id, Some(fixture.company_id));
        assert_eq!(
            event.params,
            serde_json::json!({ "search": "[anonymized]" })
        );
    }

    #[tokio::test]
    async fn a_company_of_another_kind_gets_404_and_is_audited_with_its_company() {
        let fixture = fixture();

        let response = send(
            &fixture.app,
            request("GET", "/farm")
                .header("cookie", "session=good")
                .header("x-company-id", fixture.grain_company_id.to_string()),
        )
        .await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(error_code(response).await, "not_found");
        let event = fixture.sink.last();
        assert_eq!(event.route, "/farm");
        assert_eq!(event.company_id, Some(fixture.grain_company_id));
    }

    #[tokio::test]
    async fn a_non_member_gets_403_and_is_audited_as_the_user_without_company() {
        let fixture = fixture();

        let response = send(
            &fixture.app,
            request("GET", "/partners")
                .header("cookie", "session=good")
                .header("x-company-id", Uuid::now_v7().to_string()),
        )
        .await;

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let event = fixture.sink.last();
        assert_eq!(event.actor, CallerKind::User(fixture.user_id));
        assert_eq!(event.company_id, None);
    }

    #[tokio::test]
    async fn a_known_route_with_another_method_gets_405_with_the_error_body() {
        let fixture = fixture();

        for (method, uri) in [("DELETE", "/users"), ("POST", "/farm")] {
            let response = send(
                &fixture.app,
                request(method, uri)
                    .header("cookie", "session=good")
                    .header("origin", ORIGIN),
            )
            .await;

            assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
            assert_eq!(error_code(response).await, "method_not_allowed");
        }
    }

    #[tokio::test]
    async fn an_unknown_route_gets_404_with_the_error_body_and_is_audited() {
        let fixture = fixture();

        let response = send(&fixture.app, request("GET", "/nothing/here?document=1")).await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert!(response.headers().contains_key("x-request-id"));
        assert_eq!(error_code(response).await, "not_found");
        let event = fixture.sink.last();
        assert_eq!(event.route, "/nothing/here");
        assert_eq!(
            event.params,
            serde_json::json!({ "document": "[anonymized]" })
        );
    }

    #[tokio::test]
    async fn the_audit_never_records_cookies_or_keys() {
        let fixture = fixture();

        send(
            &fixture.app,
            request("GET", "/partners")
                .header("cookie", "session=good")
                .header("authorization", "Bearer secret-key"),
        )
        .await;

        let payload = fixture.sink.events.lock().unwrap()[0].payload.to_string();
        assert!(!payload.contains("good"));
        assert!(!payload.contains("secret-key"));
    }
}
