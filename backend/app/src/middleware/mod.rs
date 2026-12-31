mod assistant_confirmation;
mod assistant_rate_limit;
mod audit;
mod authentication;
mod caller;
mod catch_panic;
mod client_ip;
pub mod company_kind;
mod cors;
mod csrf;
mod dashboard_limit;
mod media_auth_rate;
pub mod printable_forms;
pub(crate) mod rate_limit;
mod request_id;
mod request_slots;
mod response_headers;
mod service_auth;
mod timeout;
mod upload_limit;
pub mod upload_meter;
mod user_rate_limit;

use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware::{from_fn, from_fn_with_state};
use sqlx::PgPool;

use crate::assistant_operations::Operations;
use crate::config::{Config, Environment, MediaConfig};
use crate::gateways::MediaAlert;

#[cfg(test)]
pub use assistant_confirmation::Replayed;
pub use assistant_confirmation::{employee_partner_ids, former_employee_partner_ids};
pub use assistant_rate_limit::EMPLOYEES_PATH as ASSISTANT_EMPLOYEES_PATH;
pub use assistant_rate_limit::TOO_MANY as ASSISTANT_TOO_MANY;
#[cfg(test)]
pub use audit::VIEW_START_ROUTE;
pub use caller::ConnectionCompanies;
pub use timeout::{is_file_upload, is_upload};
#[cfg(test)]
pub use user_rate_limit::NoRender;

pub fn apply(router: Router, config: &Config, pool: &PgPool) -> Router {
    apply_with(router, config, pool, timeout::Timeouts::new())
}

fn apply_with(
    router: Router,
    config: &Config,
    pool: &PgPool,
    timeouts: timeout::Timeouts,
) -> Router {
    let operations = Arc::new(assistant_operations(config.cameras_enabled));
    router
        .layer(from_fn_with_state(
            &upload_meter::METER,
            upload_meter::count_single_requests,
        ))
        .layer(from_fn_with_state(
            assistant_confirmation::ConfirmationGate::new(
                pool.clone(),
                operations.clone(),
                config
                    .assistant
                    .as_ref()
                    .map_or("", |settings| settings.app_url.as_str()),
            ),
            assistant_confirmation::gate,
        ))
        .layer(from_fn_with_state(
            assistant_rate_limit::AssistantRateLimit::new(pool.clone()),
            assistant_rate_limit::limit,
        ))
        .layer(from_fn_with_state(
            user_rate_limit::UserRateLimit::new(),
            user_rate_limit::limit,
        ))
        .layer(from_fn_with_state(
            upload_limit::UploadLimit::new(),
            upload_limit::limit,
        ))
        .layer(from_fn_with_state(
            upload_limit::UploadLimit::media(),
            upload_limit::limit,
        ))
        .layer(from_fn_with_state(
            upload_limit::UploadLimit::parts(&upload_meter::METER),
            upload_limit::limit,
        ))
        .layer(from_fn_with_state(
            dashboard_limit::DashboardLimit::new(config.database_max_connections),
            dashboard_limit::limit,
        ))
        .layer(from_fn_with_state(
            request_slots::RequestSlots::new(config.database_max_connections),
            request_slots::limit,
        ))
        .layer(from_fn_with_state(
            caller::Identify::new(pool.clone(), operations),
            caller::identify,
        ))
        .layer(from_fn_with_state(
            csrf::Csrf::new(&config.allowed_origins),
            csrf::check,
        ))
        .layer(from_fn_with_state(
            authentication::Authenticate::new(pool.clone(), config.assistant.as_ref()),
            authentication::authenticate,
        ))
        .layer(from_fn_with_state(
            rate_limit::RateLimit::new(
                config
                    .assistant
                    .as_ref()
                    .map(|settings| settings.introspection_secret.as_str()),
                config.environment,
            ),
            rate_limit::limit,
        ))
        .layer(from_fn_with_state(timeouts, timeout::limit))
        // Inside CORS, the request id and the security headers: a panic answers a readable 500.
        .layer(catch_panic::layer())
        .layer(cors::layer(&config.allowed_origins))
        .layer(from_fn_with_state(
            audit::Audit::new(pool.clone()),
            audit::record,
        ))
        .layer(from_fn_with_state(
            Arc::new(config.client_ip()),
            client_ip::resolve,
        ))
        .layer(from_fn(request_id::assign))
}

const INTERNAL_BODY_LIMIT: usize = 16 * 1024;

pub fn apply_internal(
    router: Router,
    pool: &PgPool,
    media: &MediaConfig,
    alert: Option<MediaAlert>,
) -> Router {
    router
        .layer(from_fn_with_state(
            service_auth::ServiceAuth::new(service_auth::MEDIA_USER, &media.auth_secret),
            service_auth::require,
        ))
        .layer(DefaultBodyLimit::max(INTERNAL_BODY_LIMIT))
        .layer(from_fn_with_state(
            timeout::Timeouts::internal(),
            timeout::limit,
        ))
        .layer(from_fn_with_state(
            media_auth_rate::MediaAuthRate::new(media.auth_alert_per_minute, alert),
            media_auth_rate::count,
        ))
        .layer(catch_panic::layer())
        .layer(from_fn_with_state(
            audit::Audit::new(pool.clone()),
            audit::record,
        ))
        .layer(from_fn(request_id::assign))
}

fn assistant_operations(cameras_enabled: bool) -> Operations {
    let built = serde_json::to_value(crate::openapi::spec())
        .map(|spec| {
            if cameras_enabled {
                spec
            } else {
                crate::assistant_operations::without_cameras(spec)
            }
        })
        .map_err(|error| error.to_string())
        .and_then(|spec| Operations::new(&spec));
    built.unwrap_or_else(|error| {
        tracing::error!(%error, "assistant operations not classified; the assistant reaches nothing");
        Operations::default()
    })
}

pub fn secure_responses(router: Router, environment: Environment) -> Router {
    router.layer(from_fn_with_state(
        response_headers::ResponseHeaders::new(environment),
        response_headers::set,
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use axum::body::{Body, to_bytes};
    use axum::http::{HeaderValue, Request, StatusCode};
    use axum::response::Response;
    use axum::routing::{get, post};
    use serde_json::{Value, json};
    use shared_kernel::{Actor, Caller, CallerKind};
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;
    use crate::config::{ClientIpHeader, Environment};

    #[test]
    fn the_assistant_always_offers_the_service_contract_operations() {
        let without_cameras = assistant_operations(false);
        let with_cameras = assistant_operations(true);
        let contract = "/service-contracts/0196f0a0-0000-7000-8000-000000000000";
        let statement = "/service-statements/0196f0a0-0000-7000-8000-000000000000";

        for (method, path) in [
            ("GET", "/service-contracts".to_string()),
            ("POST", "/service-contracts".to_string()),
            ("GET", "/service-contracts/next-number".to_string()),
            ("GET", contract.to_string()),
            ("PATCH", contract.to_string()),
            ("DELETE", contract.to_string()),
            ("POST", format!("{contract}/close")),
            ("POST", format!("{contract}/reopen")),
            ("POST", format!("{contract}/tickets")),
            ("POST", format!("{contract}/attachments")),
            ("GET", "/service-statements".to_string()),
            ("POST", "/service-statements".to_string()),
            ("POST", "/service-statements/preview".to_string()),
            ("GET", statement.to_string()),
            ("POST", format!("{statement}/reverse")),
        ] {
            assert!(
                without_cameras.of_path(method, &path).is_some(),
                "{method} {path}"
            );
            assert!(
                with_cameras.of_path(method, &path).is_some(),
                "{method} {path}"
            );
        }
        assert!(without_cameras.of_path("GET", "/partners").is_some());
        assert!(without_cameras.of_path("GET", "/contracts").is_some());
    }

    fn config() -> Config {
        Config {
            assistant: None,
            database_url: String::new(),
            database_max_connections: 20,
            bind_address: "127.0.0.1:0".parse().unwrap(),
            environment: Environment::Production,
            allowed_origins: vec![HeaderValue::from_static("https://app.example.com")],
            client_ip_header: ClientIpHeader::XForwardedFor,
            trusted_proxy_hops: 1,
            cloudflare_ranges: Vec::new(),
            auth: auth::Settings {
                code_secret: auth::CodeSecret::new(&[7; 32]).unwrap(),
                log_codes: false,
            },
            not_charged_preview_key: finance::NotChargedPreviewKey::new(&[9; 32]).unwrap(),
            notification: notification::Settings {
                app_name: "Safra".to_string(),
                app_url: None,
            },
            awaiting_alert_mode: weighing::AwaitingAlertMode::Hourly,
            messaging: crate::config::Messaging::Log,
            certificate_key: [7; 32],
            technical_supplier: fiscal::TechnicalSupplier::default(),
            file_storage: crate::config::FileStorageSettings::Local,
            scale_app_download_base_url: None,
            fiscal_retention_purge_enabled: false,
            inventory_batch: inventory::BatchLimits::default(),
            cameras_enabled: false,
            media: None,
            typeset_concurrency: shared_kernel::typeset::DEFAULT_CONCURRENCY,
        }
    }

    #[test]
    fn the_assistant_offers_no_camera_operation_while_the_cameras_flag_is_off() {
        let off = assistant_operations(false);
        let on = assistant_operations(true);
        let camera = "/cameras/0196f0a0-0000-7000-8000-000000000000";

        for (method, path) in [
            ("GET", "/cameras".to_string()),
            ("POST", "/cameras".to_string()),
            ("GET", camera.to_string()),
            ("PATCH", camera.to_string()),
            ("DELETE", camera.to_string()),
            ("POST", format!("{camera}/rotate-key")),
            ("POST", format!("{camera}/viewer-tokens")),
        ] {
            assert!(off.of_path(method, &path).is_none(), "{method} {path}");
            assert!(on.of_path(method, &path).is_some(), "{method} {path}");
        }
        assert!(off.of_path("GET", "/partners").is_some());
    }

    async fn caller_kind(caller: Caller) -> String {
        match caller.kind() {
            CallerKind::Anonymous => "anonymous".to_string(),
            _ => "other".to_string(),
        }
    }

    async fn caller_kind_json(caller: Caller) -> axum::Json<CallerKind> {
        axum::Json(*caller.kind())
    }

    async fn actor_of(actor: Actor) -> String {
        format!("{} {}", actor.company_id(), actor.is_owner())
    }

    async fn caller_request_id(caller: Caller) -> String {
        caller
            .request_id()
            .map(|id| id.to_string())
            .unwrap_or_default()
    }

    const PANIC_MESSAGE: &str = "row 3 has no price";

    async fn panics() -> &'static str {
        panic!("{PANIC_MESSAGE}");
    }

    use crate::router::not_found;

    fn router(pool: &PgPool) -> Router {
        apply(
            Router::new()
                .route("/auth/login", post(|| async { "ok" }))
                .route("/things", post(|| async { "ok" }).get(|| async { "ok" }))
                .route("/caller", get(caller_kind))
                .route("/caller/kind", get(caller_kind_json))
                .route("/actor", get(actor_of))
                .route("/caller/request-id", get(caller_request_id))
                .route("/panics", get(panics))
                .fallback(not_found),
            &config(),
            pool,
        )
    }

    async fn send(router: &Router, request: Request<Body>) -> Response {
        router.clone().oneshot(request).await.unwrap()
    }

    async fn body_of(response: Response) -> Value {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    fn login(ip: &str) -> Request<Body> {
        Request::post("/auth/login")
            .header("x-forwarded-for", ip)
            .body(Body::empty())
            .unwrap()
    }

    #[sqlx::test]
    async fn every_response_carries_a_new_v7_request_id(pool: PgPool) {
        let router = router(&pool);

        let first = send(
            &router,
            Request::get("/things").body(Body::empty()).unwrap(),
        )
        .await;
        let second = send(
            &router,
            Request::get("/things").body(Body::empty()).unwrap(),
        )
        .await;

        let first_id: Uuid = first.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .parse()
            .unwrap();
        let second_id: Uuid = second.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(first_id.get_version_num(), 7);
        assert_ne!(first_id, second_id);
    }

    #[sqlx::test]
    async fn the_request_id_ignores_the_one_sent_by_the_client(pool: PgPool) {
        let sent = Uuid::now_v7().to_string();

        let response = send(
            &router(&pool),
            Request::get("/things")
                .header("x-request-id", &sent)
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_ne!(response.headers()["x-request-id"], sent.as_str());
    }

    #[sqlx::test]
    async fn the_caller_carries_the_request_id_of_the_response(pool: PgPool) {
        let response = send(
            &router(&pool),
            Request::get("/caller/request-id")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        let header = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_string();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(bytes, header);
    }

    #[sqlx::test]
    async fn a_request_without_credentials_is_anonymous(pool: PgPool) {
        let response = send(
            &router(&pool),
            Request::get("/caller").body(Body::empty()).unwrap(),
        )
        .await;

        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(bytes, "anonymous");
    }

    #[sqlx::test]
    async fn the_caller_is_copied_to_the_response(pool: PgPool) {
        let response = send(
            &router(&pool),
            Request::get("/things").body(Body::empty()).unwrap(),
        )
        .await;

        assert_eq!(
            response.extensions().get::<Caller>().map(Caller::kind),
            Some(&CallerKind::Anonymous)
        );
    }

    #[sqlx::test]
    async fn an_unknown_route_answers_route_not_found_with_the_error_body(pool: PgPool) {
        let response = send(
            &router(&pool),
            Request::get("/nothing").body(Body::empty()).unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert!(response.headers().contains_key("x-request-id"));
        assert_eq!(
            body_of(response).await,
            json!({ "error": { "code": "route_not_found", "message": "Endereço não encontrado." } })
        );
    }

    #[sqlx::test]
    async fn auth_routes_answer_429_after_twenty_requests_per_minute(pool: PgPool) {
        let router = router(&pool);
        for _ in 0..20 {
            assert_eq!(
                send(&router, login("203.0.113.7")).await.status(),
                StatusCode::OK
            );
        }

        let response = send(&router, login("203.0.113.7")).await;

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert!(response.headers().contains_key("x-request-id"));
        assert_eq!(
            body_of(response).await,
            json!({ "error": { "code": "too_many_requests", "message": "Muitas tentativas. Aguarde um minuto." } })
        );
    }

    #[sqlx::test]
    async fn the_auth_limit_is_per_ip(pool: PgPool) {
        let router = router(&pool);
        for _ in 0..20 {
            send(&router, login("203.0.113.7")).await;
        }

        assert_eq!(
            send(&router, login("198.51.100.4")).await.status(),
            StatusCode::OK
        );
    }

    #[sqlx::test]
    async fn other_routes_are_not_rate_limited(pool: PgPool) {
        let router = router(&pool);

        for _ in 0..25 {
            let response = send(
                &router,
                Request::get("/things")
                    .header("x-forwarded-for", "203.0.113.7")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
        }
    }

    async fn session_cookie(pool: &PgPool) -> String {
        auth::migrate(pool).await.unwrap();
        let token = Uuid::now_v7().to_string();
        sqlx::query(
            "INSERT INTO auth.sessions (id, user_id, token_hash, created_at, expires_at)
             VALUES ($1, $2, encode(sha256(convert_to($3, 'UTF8')), 'hex'), now(),
                     now() + interval '1 day')",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(&token)
        .execute(pool)
        .await
        .unwrap();
        format!("session={token}")
    }

    async fn integration_key(pool: &PgPool) -> String {
        party::migrate(pool).await.unwrap();
        auth::migrate(pool).await.unwrap();
        let (company_id, key_id) = (Uuid::now_v7(), Uuid::now_v7());
        let secret = "a-secret-only-for-these-tests";
        sqlx::query(
            "INSERT INTO party.companies (id, name, document, kind, version, created_at)
             VALUES ($1, 'Cerealista Boa Safra', '11222333000181', 'grain_merchant', 1, now())",
        )
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO auth.integration_keys
               (id, company_id, name, secret_hash, last_four, permissions, created_by, created_at)
             VALUES ($1, $2, 'Balança', encode(sha256(convert_to($3, 'UTF8')), 'hex'), 'ests',
                     ARRAY['ticket:create'], $4, now())",
        )
        .bind(key_id)
        .bind(company_id)
        .bind(secret)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        format!("Bearer {key_id}.{secret}")
    }

    fn change_with_cookie(cookie: &str, origin: Option<&str>) -> Request<Body> {
        let mut builder = Request::post("/things").header("cookie", cookie);
        if let Some(origin) = origin {
            builder = builder.header("origin", origin);
        }
        builder.body(Body::empty()).unwrap()
    }

    #[sqlx::test]
    async fn a_change_with_the_cookie_and_an_allowed_origin_passes(pool: PgPool) {
        let cookie = session_cookie(&pool).await;
        let response = send(
            &router(&pool),
            change_with_cookie(&cookie, Some("https://app.example.com")),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[sqlx::test]
    async fn a_change_with_the_cookie_from_another_origin_is_forbidden(pool: PgPool) {
        let cookie = session_cookie(&pool).await;
        let response = send(
            &router(&pool),
            change_with_cookie(&cookie, Some("https://evil.example.com")),
        )
        .await;

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            body_of(response).await,
            json!({ "error": { "code": "forbidden", "message": "Você não tem permissão para esta ação." } })
        );
    }

    #[sqlx::test]
    async fn a_change_with_the_cookie_without_origin_is_forbidden(pool: PgPool) {
        let cookie = session_cookie(&pool).await;
        let response = send(&router(&pool), change_with_cookie(&cookie, None)).await;

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[sqlx::test]
    async fn a_change_without_the_cookie_skips_the_csrf_check(pool: PgPool) {
        let response = send(
            &router(&pool),
            Request::post("/things")
                .header("origin", "https://evil.example.com")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[sqlx::test]
    async fn a_read_with_the_cookie_skips_the_csrf_check(pool: PgPool) {
        let cookie = session_cookie(&pool).await;
        let response = send(
            &router(&pool),
            Request::get("/things")
                .header("cookie", cookie)
                .header("origin", "https://evil.example.com")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    fn router_with(pool: &PgPool, client_ip_header: ClientIpHeader) -> Router {
        router_with_config(
            pool,
            Config {
                client_ip_header,
                ..config()
            },
        )
    }

    fn router_with_config(pool: &PgPool, config: Config) -> Router {
        use axum::routing::{delete, patch, put};

        apply(
            Router::new()
                .route("/auth", post(|| async { "ok" }))
                .route("/auth/login", post(|| async { "ok" }))
                .route("/auth/code", post(|| async { "ok" }))
                .route("/authors", post(|| async { "ok" }))
                .route("/authentication", post(|| async { "ok" }))
                .route("/users", post(|| async { "ok" }).get(|| async { "ok" }))
                .route(
                    "/things",
                    post(|| async { "ok" })
                        .get(|| async { "ok" })
                        .patch(|| async { "ok" })
                        .delete(|| async { "ok" })
                        .put(|| async { "ok" }),
                )
                .route("/patched", patch(|| async { "ok" }))
                .route("/deleted", delete(|| async { "ok" }))
                .route("/replaced", put(|| async { "ok" }))
                .route("/members", post(|| async { "ok" }))
                .route("/fiscal-profile/certificate", post(|| async { "ok" }))
                .fallback(not_found),
            &config,
            pool,
        )
    }

    fn call(method: &str, path: &str, headers: &[(&str, &str)]) -> Request<Body> {
        let mut builder = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        builder.body(Body::empty()).unwrap()
    }

    #[sqlx::test]
    async fn the_exact_auth_path_is_rate_limited_like_the_routes_under_it(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let headers = [("x-forwarded-for", "203.0.113.7")];
        for _ in 0..20 {
            assert_eq!(
                send(&router, call("POST", "/auth", &headers))
                    .await
                    .status(),
                StatusCode::OK
            );
        }

        assert_eq!(
            send(&router, call("POST", "/auth", &headers))
                .await
                .status(),
            StatusCode::TOO_MANY_REQUESTS
        );
    }

    #[sqlx::test]
    async fn paths_that_only_start_with_auth_are_not_rate_limited(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let headers = [("x-forwarded-for", "203.0.113.7")];

        for path in ["/authors", "/authentication"] {
            for _ in 0..25 {
                assert_eq!(
                    send(&router, call("POST", path, &headers)).await.status(),
                    StatusCode::OK,
                    "{path}"
                );
            }
        }
    }

    #[sqlx::test]
    async fn the_auth_budget_is_shared_by_every_route_under_auth(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let headers = [("x-forwarded-for", "203.0.113.7")];
        for _ in 0..10 {
            send(&router, call("POST", "/auth/login", &headers)).await;
            send(&router, call("POST", "/auth/code", &headers)).await;
        }

        assert_eq!(
            send(&router, call("POST", "/auth/login", &headers))
                .await
                .status(),
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(
            send(&router, call("POST", "/auth/code", &headers))
                .await
                .status(),
            StatusCode::TOO_MANY_REQUESTS
        );
    }

    #[sqlx::test]
    async fn sign_up_answers_429_after_twenty_requests_per_minute(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let headers = [("x-forwarded-for", "203.0.113.7")];
        for _ in 0..20 {
            assert_eq!(
                send(&router, call("POST", "/users", &headers))
                    .await
                    .status(),
                StatusCode::OK
            );
        }

        let response = send(&router, call("POST", "/users", &headers)).await;

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[sqlx::test]
    async fn sign_up_shares_the_auth_budget(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let headers = [("x-forwarded-for", "203.0.113.7")];
        for _ in 0..10 {
            send(&router, call("POST", "/auth/login", &headers)).await;
            send(&router, call("POST", "/users", &headers)).await;
        }

        assert_eq!(
            send(&router, call("POST", "/users", &headers))
                .await
                .status(),
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(
            send(&router, call("POST", "/auth/login", &headers))
                .await
                .status(),
            StatusCode::TOO_MANY_REQUESTS
        );
    }

    #[sqlx::test]
    async fn only_the_sign_up_is_limited_on_users(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let headers = [("x-forwarded-for", "203.0.113.7")];

        for _ in 0..25 {
            assert_eq!(
                send(&router, call("GET", "/users", &headers))
                    .await
                    .status(),
                StatusCode::OK
            );
        }
    }

    #[sqlx::test]
    async fn the_auth_limit_does_not_block_other_routes_of_the_same_ip(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let headers = [("x-forwarded-for", "203.0.113.7")];
        for _ in 0..21 {
            send(&router, call("POST", "/auth/login", &headers)).await;
        }

        assert_eq!(
            send(&router, call("GET", "/things", &headers))
                .await
                .status(),
            StatusCode::OK
        );
    }

    #[sqlx::test]
    async fn the_address_the_trusted_proxy_appended_is_the_one_counted(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        for forged in 0..20 {
            let chain = format!("10.0.0.{forged}, 203.0.113.7");
            let response = send(
                &router,
                call(
                    "POST",
                    "/auth/login",
                    &[("x-forwarded-for", chain.as_str())],
                ),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
        }

        let response = send(
            &router,
            call(
                "POST",
                "/auth/login",
                &[("x-forwarded-for", "10.0.0.99, 203.0.113.7")],
            ),
        )
        .await;

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[sqlx::test]
    async fn without_trusted_proxies_a_forged_x_forwarded_for_does_not_dodge_the_limit(
        pool: PgPool,
    ) {
        let router = router_with_config(
            &pool,
            Config {
                trusted_proxy_hops: 0,
                ..config()
            },
        );
        for attempt in 0..20 {
            let forged = format!("198.51.100.{attempt}");
            let response = send(
                &router,
                call(
                    "POST",
                    "/auth/login",
                    &[("x-forwarded-for", forged.as_str())],
                ),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
        }

        let response = send(
            &router,
            call("POST", "/auth/login", &[("x-forwarded-for", "192.0.2.200")]),
        )
        .await;

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[sqlx::test]
    async fn ipv6_clients_of_the_same_64_network_share_the_budget(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        for host in 0..20 {
            let address = format!("2001:db8:aa:bb::{host:x}");
            let response = send(
                &router,
                call(
                    "POST",
                    "/auth/login",
                    &[("x-forwarded-for", address.as_str())],
                ),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
        }

        let same_network = send(
            &router,
            call(
                "POST",
                "/auth/login",
                &[("x-forwarded-for", "2001:db8:aa:bb:ffff::1")],
            ),
        )
        .await;
        let next_network = send(
            &router,
            call(
                "POST",
                "/auth/login",
                &[("x-forwarded-for", "2001:db8:aa:bc::1")],
            ),
        )
        .await;

        assert_eq!(same_network.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(next_network.status(), StatusCode::OK);
    }

    fn post_as(path: &str, cookie: &str, ip: &str) -> Request<Body> {
        call(
            "POST",
            path,
            &[
                ("cookie", cookie),
                ("origin", "https://app.example.com"),
                ("x-forwarded-for", ip),
            ],
        )
    }

    #[sqlx::test]
    async fn adding_members_shares_the_ip_budget_of_the_auth_routes(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let cookie = session_cookie(&pool).await;
        for _ in 0..19 {
            send(
                &router,
                call("POST", "/auth/login", &[("x-forwarded-for", "203.0.113.7")]),
            )
            .await;
        }

        let last = send(&router, post_as("/members", &cookie, "203.0.113.7")).await;
        let over = send(&router, post_as("/members", &cookie, "203.0.113.7")).await;

        assert_eq!(last.status(), StatusCode::OK);
        assert_eq!(over.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[sqlx::test]
    async fn a_user_adds_at_most_twenty_members_per_hour_from_any_ip(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let (ana, bruno) = (session_cookie(&pool).await, session_cookie(&pool).await);
        for attempt in 0..20 {
            let ip = format!("198.51.100.{attempt}");
            let response = send(&router, post_as("/members", &ana, &ip)).await;
            assert_eq!(response.status(), StatusCode::OK);
        }

        let over = send(&router, post_as("/members", &ana, "192.0.2.1")).await;
        let other_user = send(&router, post_as("/members", &bruno, "192.0.2.2")).await;

        assert_eq!(over.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            body_of(over).await,
            json!({ "error": {
                "code": "too_many_requests",
                "message": "Muitas tentativas. Tente novamente mais tarde."
            } })
        );
        assert_eq!(other_user.status(), StatusCode::OK);
    }

    #[sqlx::test]
    async fn a_user_uploads_at_most_five_certificates_per_ten_minutes(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let (ana, bruno) = (session_cookie(&pool).await, session_cookie(&pool).await);
        for _ in 0..5 {
            let response = send(
                &router,
                post_as("/fiscal-profile/certificate", &ana, "203.0.113.7"),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
        }

        let over = send(
            &router,
            post_as("/fiscal-profile/certificate", &ana, "203.0.113.7"),
        )
        .await;
        let other_user = send(
            &router,
            post_as("/fiscal-profile/certificate", &bruno, "203.0.113.7"),
        )
        .await;

        assert_eq!(over.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(other_user.status(), StatusCode::OK);
    }

    fn post_with_key(path: &str, key: &str, ip: &str) -> Request<Body> {
        call(
            "POST",
            path,
            &[("authorization", key), ("x-forwarded-for", ip)],
        )
    }

    #[sqlx::test]
    async fn an_integration_key_has_a_member_budget_apart_from_every_user(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let key = integration_key(&pool).await;
        let cookie = session_cookie(&pool).await;
        for attempt in 0..20 {
            let ip = format!("198.51.100.{attempt}");
            let response = send(&router, post_with_key("/members", &key, &ip)).await;
            assert_eq!(response.status(), StatusCode::OK);
        }

        let key_over = send(&router, post_with_key("/members", &key, "192.0.2.1")).await;
        let user = send(&router, post_as("/members", &cookie, "192.0.2.2")).await;

        assert_eq!(key_over.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(user.status(), StatusCode::OK);
    }

    #[sqlx::test]
    async fn a_user_and_a_key_do_not_share_the_certificate_budget(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let key = integration_key(&pool).await;
        let cookie = session_cookie(&pool).await;
        for _ in 0..5 {
            let response = send(
                &router,
                post_with_key("/fiscal-profile/certificate", &key, "203.0.113.7"),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
        }

        let key_over = send(
            &router,
            post_with_key("/fiscal-profile/certificate", &key, "203.0.113.7"),
        )
        .await;
        let user = send(
            &router,
            post_as("/fiscal-profile/certificate", &cookie, "203.0.113.7"),
        )
        .await;

        assert_eq!(key_over.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(user.status(), StatusCode::OK);
    }

    #[sqlx::test]
    async fn a_forged_origin_does_not_use_up_the_budget_of_the_user_it_targets(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let cookie = session_cookie(&pool).await;
        for attempt in 0..25 {
            let ip = format!("198.51.100.{attempt}");
            let forged = send(
                &router,
                call(
                    "POST",
                    "/fiscal-profile/certificate",
                    &[
                        ("cookie", cookie.as_str()),
                        ("origin", "https://evil.example.com"),
                        ("x-forwarded-for", ip.as_str()),
                    ],
                ),
            )
            .await;
            assert_eq!(forged.status(), StatusCode::FORBIDDEN);
        }

        for _ in 0..5 {
            let response = send(
                &router,
                post_as("/fiscal-profile/certificate", &cookie, "203.0.113.7"),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
        }
    }

    #[sqlx::test]
    async fn the_query_string_does_not_give_a_new_budget(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let cookie = session_cookie(&pool).await;
        for attempt in 0..20 {
            let path = format!("/members?attempt={attempt}");
            let ip = format!("198.51.100.{attempt}");
            let response = send(&router, post_as(&path, &cookie, &ip)).await;
            assert_eq!(response.status(), StatusCode::OK);
        }

        let over = send(
            &router,
            post_as("/members?attempt=again", &cookie, "192.0.2.1"),
        )
        .await;

        assert_eq!(over.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[sqlx::test]
    async fn other_spellings_of_a_limited_path_reach_no_handler(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let cookie = session_cookie(&pool).await;

        for path in [
            "/%6Dembers",
            "/members/",
            "//members",
            "/Members",
            "/MEMBERS",
            "/members%2F",
            "/members;x=1",
            "/./members",
            "/members/.",
            "/fiscal-profile/%63ertificate",
            "/fiscal-profile/certificate/",
            "/auth%2Fcodes",
            "/%61uth/codes",
        ] {
            let response = send(&router, post_as(path, &cookie, "203.0.113.7")).await;

            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
        }
    }

    #[sqlx::test]
    async fn a_user_stopped_by_the_member_limit_is_recorded_as_that_user(pool: PgPool) {
        let (cookie, user_id, _) = member_session(&pool, "owner").await;
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        for attempt in 0..20 {
            let ip = format!("198.51.100.{attempt}");
            send(&router, post_as("/members", &cookie, &ip)).await;
        }

        let over = send(&router, post_as("/members", &cookie, "192.0.2.1")).await;

        assert_eq!(over.status(), StatusCode::TOO_MANY_REQUESTS);
        let records = request_records(&pool).await;
        let last = records.last().unwrap();
        assert_eq!(last["status"], 429);
        assert_eq!(last["route"], "/members");
        assert_eq!(last["actor"], json!({ "kind": "user", "id": user_id }));
    }

    fn behind_cloudflare(pool: &PgPool) -> Router {
        router_with_config(
            pool,
            Config {
                client_ip_header: ClientIpHeader::CfConnectingIp,
                cloudflare_ranges: vec![crate::config::IpRange::parse("173.245.48.0/20").unwrap()],
                ..config()
            },
        )
    }

    #[sqlx::test]
    async fn behind_cloudflare_the_visitor_is_counted_whichever_cloudflare_server_forwards_it(
        pool: PgPool,
    ) {
        let router = behind_cloudflare(&pool);
        for server in 0..20 {
            let chain = format!("198.51.100.{server}, 173.245.48.{server}");
            let response = send(
                &router,
                call(
                    "POST",
                    "/auth/login",
                    &[
                        ("cf-connecting-ip", "203.0.113.7"),
                        ("x-forwarded-for", chain.as_str()),
                    ],
                ),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
        }

        let response = send(
            &router,
            call(
                "POST",
                "/auth/login",
                &[
                    ("cf-connecting-ip", "203.0.113.7"),
                    ("x-forwarded-for", "173.245.48.99"),
                ],
            ),
        )
        .await;

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[sqlx::test]
    async fn a_client_that_skips_cloudflare_cannot_choose_its_ip_with_the_header(pool: PgPool) {
        let router = behind_cloudflare(&pool);
        for attempt in 0..20 {
            let forged = format!("198.51.100.{attempt}");
            let response = send(
                &router,
                call(
                    "POST",
                    "/auth/login",
                    &[
                        ("cf-connecting-ip", forged.as_str()),
                        ("x-forwarded-for", "192.0.2.200"),
                    ],
                ),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
        }

        let response = send(
            &router,
            call(
                "POST",
                "/auth/login",
                &[
                    ("cf-connecting-ip", "198.51.100.250"),
                    ("x-forwarded-for", "192.0.2.200"),
                ],
            ),
        )
        .await;

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[sqlx::test]
    async fn every_method_that_changes_data_needs_an_allowed_origin_with_the_cookie(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let cookie = session_cookie(&pool).await;
        let headers = [
            ("cookie", cookie.as_str()),
            ("origin", "https://evil.example.com"),
        ];

        for (method, path) in [
            ("POST", "/things"),
            ("PATCH", "/patched"),
            ("DELETE", "/deleted"),
            ("PUT", "/replaced"),
        ] {
            let response = send(&router, call(method, path, &headers)).await;

            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method}");
            assert!(response.headers().contains_key("x-request-id"), "{method}");
        }
    }

    #[sqlx::test]
    async fn every_method_that_changes_data_passes_with_the_cookie_and_an_allowed_origin(
        pool: PgPool,
    ) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let cookie = format!("theme=dark; {}", session_cookie(&pool).await);
        let headers = [
            ("cookie", cookie.as_str()),
            ("origin", "https://app.example.com"),
        ];

        for (method, path) in [
            ("POST", "/things"),
            ("PATCH", "/patched"),
            ("DELETE", "/deleted"),
            ("PUT", "/replaced"),
        ] {
            let response = send(&router, call(method, path, &headers)).await;

            assert_eq!(response.status(), StatusCode::OK, "{method}");
        }
    }

    #[sqlx::test]
    async fn a_change_with_a_bearer_key_and_no_cookie_skips_the_csrf_check(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let key = integration_key(&pool).await;

        let response = send(
            &router,
            call(
                "POST",
                "/things",
                &[
                    ("authorization", key.as_str()),
                    ("origin", "https://evil.example.com"),
                ],
            ),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[sqlx::test]
    async fn a_cookie_that_only_looks_like_the_session_does_not_trigger_the_csrf_check(
        pool: PgPool,
    ) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);

        let response = send(
            &router,
            call(
                "POST",
                "/things",
                &[
                    ("cookie", "session_hint=1"),
                    ("origin", "https://evil.example.com"),
                ],
            ),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[sqlx::test]
    async fn the_origin_must_match_exactly(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let cookie = session_cookie(&pool).await;

        for origin in [
            "https://app.example.com.evil.com",
            "http://app.example.com",
            "https://app.example.com:8443",
            "https://APP.example.com ",
            "null",
        ] {
            let response = send(
                &router,
                call(
                    "POST",
                    "/things",
                    &[("cookie", cookie.as_str()), ("origin", origin)],
                ),
            )
            .await;

            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{origin}");
        }
    }

    #[sqlx::test]
    async fn the_rate_limit_runs_before_the_csrf_check(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let headers = [
            ("x-forwarded-for", "203.0.113.7"),
            ("cookie", "session=abc"),
            ("origin", "https://evil.example.com"),
        ];
        for _ in 0..20 {
            send(&router, call("POST", "/auth/login", &headers)).await;
        }

        let response = send(&router, call("POST", "/auth/login", &headers)).await;

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[sqlx::test]
    async fn a_preflight_does_not_use_up_the_auth_budget(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        for _ in 0..30 {
            let response = send(
                &router,
                call(
                    "OPTIONS",
                    "/auth/login",
                    &[
                        ("x-forwarded-for", "203.0.113.7"),
                        ("origin", "https://app.example.com"),
                        ("access-control-request-method", "POST"),
                    ],
                ),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
        }

        let response = send(
            &router,
            call("POST", "/auth/login", &[("x-forwarded-for", "203.0.113.7")]),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[sqlx::test]
    async fn rejected_responses_still_carry_the_cors_headers_of_a_listed_origin(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::XForwardedFor);
        let headers = [
            ("x-forwarded-for", "203.0.113.7"),
            ("origin", "https://app.example.com"),
        ];
        for _ in 0..20 {
            send(&router, call("POST", "/auth/login", &headers)).await;
        }

        let response = send(&router, call("POST", "/auth/login", &headers)).await;

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            response.headers()["access-control-allow-origin"],
            "https://app.example.com"
        );
        assert_eq!(
            response.headers()["access-control-allow-credentials"],
            "true"
        );
    }

    #[sqlx::test]
    async fn cors_allows_only_the_documented_headers_and_methods(pool: PgPool) {
        let response = send(&router(&pool), preflight("https://app.example.com")).await;

        assert_eq!(response.headers()["access-control-max-age"], "7200");
        let methods = response.headers()["access-control-allow-methods"]
            .to_str()
            .unwrap()
            .to_string();
        let headers = response.headers()["access-control-allow-headers"]
            .to_str()
            .unwrap()
            .to_string();
        for method in ["GET", "POST", "PATCH", "DELETE"] {
            assert!(methods.contains(method), "{method}");
        }
        for header in [
            "content-type",
            "authorization",
            "x-company-id",
            "idempotency-key",
            "part-sha256",
        ] {
            assert!(headers.contains(header), "{header}");
        }
        assert!(!headers.contains('*'));
    }

    #[sqlx::test]
    async fn the_preflight_of_a_document_upload_allows_the_idempotency_key(pool: PgPool) {
        for path in [
            "/documents",
            "/documents/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/replace",
        ] {
            let request = Request::options(path)
                .header("origin", "https://app.example.com")
                .header("access-control-request-method", "POST")
                .header(
                    "access-control-request-headers",
                    "content-type,x-company-id,idempotency-key",
                )
                .body(Body::empty())
                .unwrap();

            let response = send(&router(&pool), request).await;

            assert!(response.status().is_success(), "{path}");
            assert_eq!(
                response.headers()["access-control-allow-origin"],
                "https://app.example.com",
                "{path}"
            );
            assert!(
                response.headers()["access-control-allow-headers"]
                    .to_str()
                    .unwrap()
                    .contains("idempotency-key"),
                "{path}"
            );
        }
    }

    #[sqlx::test]
    async fn the_preflight_of_a_part_allows_the_put_with_its_digest(pool: PgPool) {
        let request = Request::options("/uploads/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/parts/1")
            .header("origin", "https://app.example.com")
            .header("access-control-request-method", "PUT")
            .header(
                "access-control-request-headers",
                "content-type,part-sha256,x-company-id",
            )
            .body(Body::empty())
            .unwrap();

        let response = send(&router(&pool), request).await;

        assert!(response.status().is_success());
        let allowed = |name: &str| response.headers()[name].to_str().unwrap().to_string();
        assert!(allowed("access-control-allow-headers").contains("part-sha256"));
        for method in ["PUT", "DELETE"] {
            assert!(allowed("access-control-allow-methods").contains(method));
        }
    }

    fn preflight(origin: &str) -> Request<Body> {
        Request::options("/things")
            .header("origin", origin)
            .header("access-control-request-method", "POST")
            .header(
                "access-control-request-headers",
                "content-type,x-company-id",
            )
            .body(Body::empty())
            .unwrap()
    }

    #[sqlx::test]
    async fn cors_allows_a_listed_origin_with_credentials(pool: PgPool) {
        let response = send(&router(&pool), preflight("https://app.example.com")).await;

        assert_eq!(
            response.headers()["access-control-allow-origin"],
            "https://app.example.com"
        );
        assert_eq!(
            response.headers()["access-control-allow-credentials"],
            "true"
        );
    }

    #[sqlx::test]
    async fn cors_ignores_an_origin_that_is_not_listed(pool: PgPool) {
        let response = send(&router(&pool), preflight("https://evil.example.com")).await;

        assert!(
            !response
                .headers()
                .contains_key("access-control-allow-origin")
        );
    }

    #[sqlx::test]
    async fn cors_exposes_the_request_id_and_the_file_name_of_a_download(pool: PgPool) {
        let response = send(
            &router(&pool),
            Request::get("/things")
                .header("origin", "https://app.example.com")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(
            response.headers()["access-control-expose-headers"],
            "x-request-id,content-disposition"
        );
    }

    async fn member_session(pool: &PgPool, role: &str) -> (String, Uuid, Uuid) {
        party::migrate(pool).await.unwrap();
        let cookie = session_cookie(pool).await;
        let token = cookie.trim_start_matches("session=").to_string();
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "UPDATE auth.sessions SET user_id = $1
             WHERE token_hash = encode(sha256(convert_to($2, 'UTF8')), 'hex')",
        )
        .bind(user_id)
        .bind(&token)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO party.users (id, name, email, phone, document, confirmed_at, created_at)
             VALUES ($1, 'Ana', 'ana@example.com', '+5514999999999', '52998224725', now(), now())",
        )
        .bind(user_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO party.companies (id, name, document, kind, version, created_at)
             VALUES ($1, 'Fazenda Santa Rita', '11444777000161', 'farm', 1, now())",
        )
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO party.members (id, company_id, user_id, role, created_at)
             VALUES ($1, $2, $3, $4, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(user_id)
        .bind(role)
        .execute(pool)
        .await
        .unwrap();
        (cookie, user_id, company_id)
    }

    fn get_with(path: &str, headers: &[(&str, &str)]) -> Request<Body> {
        let mut builder = Request::get(path);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        builder.body(Body::empty()).unwrap()
    }

    #[sqlx::test]
    async fn a_valid_session_cookie_makes_the_caller_its_user(pool: PgPool) {
        let (cookie, user_id, _) = member_session(&pool, "owner").await;

        let response = send(
            &router(&pool),
            get_with("/caller/kind", &[("cookie", cookie.as_str())]),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            body_of(response).await,
            json!({ "kind": "user", "id": user_id })
        );
    }

    #[sqlx::test]
    async fn a_cookie_that_does_not_authenticate_gets_401_and_is_cleared(pool: PgPool) {
        auth::migrate(&pool).await.unwrap();

        let response = send(
            &router(&pool),
            get_with("/caller/kind", &[("cookie", "session=expired-or-unknown")]),
        )
        .await;

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let cleared = response.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .to_string();
        assert!(cleared.starts_with("session=;"));
        assert!(cleared.contains("Max-Age=0"));
        assert!(cleared.contains("Path=/"));
        assert_eq!(body_of(response).await["error"]["code"], "unauthenticated");
    }

    #[sqlx::test]
    async fn a_key_that_does_not_authenticate_gets_401(pool: PgPool) {
        auth::migrate(&pool).await.unwrap();
        let unknown = format!("Bearer {}.secret", Uuid::now_v7());

        for value in [unknown.as_str(), "Bearer not-a-key", "Bearer"] {
            let response = send(
                &router(&pool),
                get_with("/caller/kind", &[("authorization", value)]),
            )
            .await;

            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{value}");
        }
    }

    #[sqlx::test]
    async fn an_authorization_of_another_scheme_is_ignored(pool: PgPool) {
        let (cookie, user_id, _) = member_session(&pool, "owner").await;

        let alone = send(
            &router(&pool),
            get_with("/caller/kind", &[("authorization", "Basic dXNlcjpwYXNz")]),
        )
        .await;
        let with_cookie = send(
            &router(&pool),
            get_with(
                "/caller/kind",
                &[
                    ("authorization", "Basic dXNlcjpwYXNz"),
                    ("cookie", cookie.as_str()),
                ],
            ),
        )
        .await;

        assert_eq!(alone.status(), StatusCode::OK);
        assert_eq!(body_of(alone).await, json!({ "kind": "anonymous" }));
        assert_eq!(
            body_of(with_cookie).await,
            json!({ "kind": "user", "id": user_id })
        );
    }

    #[sqlx::test]
    async fn a_stale_or_malformed_company_header_is_ignored_by_routes_without_a_company(
        pool: PgPool,
    ) {
        let (cookie, user_id, _) = member_session(&pool, "owner").await;
        let stranger = Uuid::now_v7().to_string();

        for header in [stranger.as_str(), "42"] {
            let response = send(
                &router(&pool),
                get_with(
                    "/caller/kind",
                    &[("cookie", cookie.as_str()), ("x-company-id", header)],
                ),
            )
            .await;

            assert_eq!(response.status(), StatusCode::OK, "{header}");
            assert_eq!(
                body_of(response).await,
                json!({ "kind": "user", "id": user_id })
            );
        }
    }

    #[sqlx::test]
    async fn a_key_acts_for_its_own_company_and_ignores_the_company_header(pool: PgPool) {
        let key = integration_key(&pool).await;
        let company_id: Uuid = sqlx::query_scalar("SELECT company_id FROM auth.integration_keys")
            .fetch_one(&pool)
            .await
            .unwrap();

        let response = send(
            &router(&pool),
            get_with(
                "/actor",
                &[
                    ("authorization", key.as_str()),
                    ("x-company-id", &Uuid::now_v7().to_string()),
                ],
            ),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(bytes, format!("{company_id} false"));
    }

    #[sqlx::test]
    async fn a_member_with_the_company_header_gets_an_actor_of_that_company(pool: PgPool) {
        let (cookie, _, company_id) = member_session(&pool, "owner").await;

        let response = send(
            &router(&pool),
            get_with(
                "/actor",
                &[
                    ("cookie", cookie.as_str()),
                    ("x-company-id", &company_id.to_string()),
                ],
            ),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.extensions().get::<Actor>().map(Actor::company_id),
            Some(company_id)
        );
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(bytes, format!("{company_id} true"));
    }

    #[sqlx::test]
    async fn a_user_who_is_not_a_member_of_the_company_gets_403(pool: PgPool) {
        let (cookie, _, _) = member_session(&pool, "restricted").await;

        let response = send(
            &router(&pool),
            get_with(
                "/actor",
                &[
                    ("cookie", cookie.as_str()),
                    ("x-company-id", &Uuid::now_v7().to_string()),
                ],
            ),
        )
        .await;

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(response.extensions().get::<Caller>().is_some());
    }

    #[sqlx::test]
    async fn a_company_header_that_is_not_a_uuid_gets_400(pool: PgPool) {
        let (cookie, _, _) = member_session(&pool, "owner").await;

        let response = send(
            &router(&pool),
            get_with(
                "/actor",
                &[("cookie", cookie.as_str()), ("x-company-id", "42")],
            ),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await["error"]["code"], "bad_request");
    }

    #[sqlx::test]
    async fn without_the_company_header_a_user_has_no_active_company(pool: PgPool) {
        let (cookie, _, _) = member_session(&pool, "owner").await;

        let response = send(
            &router(&pool),
            get_with("/actor", &[("cookie", cookie.as_str())]),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await["error"]["code"], "company_required");
    }

    #[sqlx::test]
    async fn a_key_whose_company_was_removed_gets_401_before_its_revocation_arrives(pool: PgPool) {
        let key = integration_key(&pool).await;
        sqlx::query("UPDATE party.companies SET deleted_at = now()")
            .execute(&pool)
            .await
            .unwrap();

        let response = send(
            &router(&pool),
            get_with("/actor", &[("authorization", key.as_str())]),
        )
        .await;

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(body_of(response).await["error"]["code"], "unauthenticated");
    }

    #[sqlx::test]
    async fn a_member_of_a_removed_company_and_a_removed_member_get_403(pool: PgPool) {
        let (cookie, _, company_id) = member_session(&pool, "owner").await;
        let headers = [
            ("cookie", cookie.as_str()),
            ("x-company-id", &company_id.to_string()),
        ]
        .map(|(name, value)| (name, value.to_string()));
        let request = || {
            let headers: Vec<(&str, &str)> = headers
                .iter()
                .map(|(name, value)| (*name, value.as_str()))
                .collect();
            get_with("/actor", &headers)
        };

        sqlx::query("UPDATE party.companies SET deleted_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        let company_removed = send(&router(&pool), request()).await;
        sqlx::query("UPDATE party.companies SET deleted_at = NULL")
            .execute(&pool)
            .await
            .unwrap();
        let company_back = send(&router(&pool), request()).await;
        sqlx::query("UPDATE party.members SET deleted_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        let member_removed = send(&router(&pool), request()).await;

        assert_eq!(company_removed.status(), StatusCode::FORBIDDEN);
        assert_eq!(company_back.status(), StatusCode::OK);
        assert_eq!(member_removed.status(), StatusCode::FORBIDDEN);
    }

    #[sqlx::test]
    async fn with_a_key_and_a_valid_cookie_the_key_decides_who_is_calling(pool: PgPool) {
        let (cookie, _, user_company) = member_session(&pool, "owner").await;
        let key = integration_key(&pool).await;
        let (key_id, key_company): (Uuid, Uuid) =
            sqlx::query_as("SELECT id, company_id FROM auth.integration_keys")
                .fetch_one(&pool)
                .await
                .unwrap();
        let headers = [
            ("authorization", key.as_str()),
            ("cookie", cookie.as_str()),
            ("x-company-id", &user_company.to_string()),
        ];

        let actor = send(&router(&pool), get_with("/actor", &headers)).await;
        let kind = send(&router(&pool), get_with("/caller/kind", &headers)).await;

        assert_eq!(actor.status(), StatusCode::OK);
        let bytes = to_bytes(actor.into_body(), usize::MAX).await.unwrap();
        assert_eq!(bytes, format!("{key_company} false"));
        assert_eq!(
            body_of(kind).await,
            json!({ "kind": "integration", "id": key_id })
        );
    }

    #[sqlx::test]
    async fn a_bad_key_with_a_valid_cookie_gets_401_and_the_cookie_is_not_used(pool: PgPool) {
        let (cookie, _, company_id) = member_session(&pool, "owner").await;

        let response = send(
            &router(&pool),
            get_with(
                "/actor",
                &[
                    (
                        "authorization",
                        "Bearer 0196f0a0-0000-7000-8000-000000000000.nope",
                    ),
                    ("cookie", cookie.as_str()),
                    ("x-company-id", &company_id.to_string()),
                ],
            ),
        )
        .await;

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(!response.headers().contains_key("set-cookie"));
    }

    async fn request_records(pool: &PgPool) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events
             WHERE event_type = 'RequestHandled' ORDER BY created_at, id",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[sqlx::test]
    async fn every_request_is_recorded_with_its_actor_status_ip_and_user_agent(pool: PgPool) {
        let (cookie, user_id, company_id) = member_session(&pool, "owner").await;

        let response = send(
            &router(&pool),
            get_with(
                "/actor?search=Jo%C3%A3o&page=2",
                &[
                    ("cookie", cookie.as_str()),
                    ("x-company-id", &company_id.to_string()),
                    ("x-forwarded-for", "203.0.113.7"),
                    ("user-agent", "Mozilla/5.0"),
                ],
            ),
        )
        .await;

        let request_id = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_string();
        let records = request_records(&pool).await;
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert_eq!(record["request_id"], request_id.as_str());
        assert_eq!(record["actor"], json!({ "kind": "user", "id": user_id }));
        assert_eq!(record["company_id"], json!(company_id));
        assert_eq!(record["method"], "GET");
        assert_eq!(record["route"], "/actor");
        assert_eq!(
            record["params"]["query"],
            json!({ "search": "[anonymized]", "page": "2" })
        );
        assert_eq!(record["status"], 200);
        assert_eq!(record["ip"], "203.0.113.7");
        assert_eq!(record["user_agent"], "Mozilla/5.0");
        assert!(!record.to_string().contains(&cookie));
    }

    #[sqlx::test]
    async fn a_route_that_takes_only_the_caller_is_recorded_without_the_company(pool: PgPool) {
        let (cookie, user_id, company_id) = member_session(&pool, "owner").await;

        let response = send(
            &router(&pool),
            get_with(
                "/caller/kind",
                &[
                    ("cookie", cookie.as_str()),
                    ("x-company-id", &company_id.to_string()),
                ],
            ),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        assert!(response.extensions().get::<Actor>().is_none());
        let records = request_records(&pool).await;
        assert_eq!(records.len(), 1);
        assert_eq!(
            records[0]["actor"],
            json!({ "kind": "user", "id": user_id })
        );
        assert_eq!(records[0]["company_id"], Value::Null);
    }

    fn router_with_a_short_timeout(pool: &PgPool) -> Router {
        async fn slow_actor(actor: Actor) -> String {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            actor.company_id().to_string()
        }
        async fn slow_caller(caller: Caller) -> String {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            caller_kind(caller).await
        }

        apply_with(
            Router::new()
                .route("/actor/slow", get(slow_actor))
                .route("/caller/slow", get(slow_caller)),
            &config(),
            pool,
            timeout::Timeouts::with_default(std::time::Duration::from_secs(2)),
        )
    }

    #[sqlx::test]
    async fn a_timed_out_request_keeps_its_actor_and_company(pool: PgPool) {
        let (cookie, user_id, company_id) = member_session(&pool, "owner").await;

        let response = send(
            &router_with_a_short_timeout(&pool),
            get_with(
                "/actor/slow",
                &[
                    ("cookie", cookie.as_str()),
                    ("x-company-id", &company_id.to_string()),
                ],
            ),
        )
        .await;

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let records = request_records(&pool).await;
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["status"], 503);
        assert_eq!(
            records[0]["actor"],
            json!({ "kind": "user", "id": user_id })
        );
        assert_eq!(records[0]["company_id"], json!(company_id));
    }

    #[sqlx::test]
    async fn a_timed_out_route_that_takes_only_the_caller_keeps_the_user_without_the_company(
        pool: PgPool,
    ) {
        let (cookie, user_id, company_id) = member_session(&pool, "owner").await;

        send(
            &router_with_a_short_timeout(&pool),
            get_with(
                "/caller/slow",
                &[
                    ("cookie", cookie.as_str()),
                    ("x-company-id", &company_id.to_string()),
                ],
            ),
        )
        .await;

        let records = request_records(&pool).await;
        assert_eq!(records[0]["status"], 503);
        assert_eq!(
            records[0]["actor"],
            json!({ "kind": "user", "id": user_id })
        );
        assert_eq!(records[0]["company_id"], Value::Null);
    }

    async fn company_of_the_key(pool: &PgPool) -> Uuid {
        sqlx::query_scalar("SELECT company_id FROM auth.integration_keys")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test]
    async fn a_key_on_a_route_that_takes_only_the_caller_is_recorded_with_its_company(
        pool: PgPool,
    ) {
        let key = integration_key(&pool).await;
        let company_id = company_of_the_key(&pool).await;

        let response = send(
            &router(&pool),
            get_with("/caller/kind", &[("authorization", key.as_str())]),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        let records = request_records(&pool).await;
        assert_eq!(records[0]["actor"]["kind"], "integration");
        assert_eq!(records[0]["company_id"], json!(company_id));
    }

    #[sqlx::test]
    async fn a_key_of_a_removed_company_is_recorded_with_that_company(pool: PgPool) {
        let key = integration_key(&pool).await;
        let company_id = company_of_the_key(&pool).await;
        sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
            .bind(company_id)
            .execute(&pool)
            .await
            .unwrap();

        let response = send(
            &router(&pool),
            get_with("/caller/kind", &[("authorization", key.as_str())]),
        )
        .await;

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let records = request_records(&pool).await;
        assert_eq!(records[0]["status"], 401);
        assert_eq!(records[0]["company_id"], json!(company_id));
    }

    #[sqlx::test]
    async fn the_ninth_request_of_a_key_waits_for_one_to_end(pool: PgPool) {
        let key = integration_key(&pool).await;
        let entered = Arc::new(tokio::sync::Semaphore::new(0));
        let release = Arc::new(tokio::sync::Semaphore::new(0));
        let (inside, held) = (Arc::clone(&entered), Arc::clone(&release));
        let router = apply(
            Router::new().route(
                "/things",
                get(move || async move {
                    inside.add_permits(1);
                    held.acquire().await.unwrap().forget();
                    "ok"
                }),
            ),
            &config(),
            &pool,
        );
        let requests: Vec<_> = (0..9)
            .map(|_| {
                let request = get_with("/things", &[("authorization", key.as_str())]);
                tokio::spawn(router.clone().oneshot(request))
            })
            .collect();

        entered.acquire_many(8).await.unwrap().forget();
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        assert_eq!(entered.available_permits(), 0);
        release.add_permits(9);

        for request in requests {
            assert_eq!(request.await.unwrap().unwrap().status(), StatusCode::OK);
        }
    }

    struct HeldUploads {
        router: Router,
        release: Arc<tokio::sync::Semaphore>,
        inside: Arc<std::sync::atomic::AtomicUsize>,
        holders: Vec<tokio::task::JoinHandle<StatusCode>>,
    }

    impl HeldUploads {
        fn new(pool: &PgPool) -> Self {
            let release = Arc::new(tokio::sync::Semaphore::new(0));
            let inside = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let held = {
                let release = Arc::clone(&release);
                let inside = Arc::clone(&inside);
                move || {
                    let release = Arc::clone(&release);
                    let inside = Arc::clone(&inside);
                    async move {
                        inside.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        release.acquire().await.unwrap().forget();
                        "ok"
                    }
                }
            };
            let router = apply(
                Router::new()
                    .route("/invoices", post(held.clone()))
                    .route("/fiscal-profile/certificate", post(held))
                    .route("/partners", post(|| async { "ok" }))
                    .fallback(not_found),
                &config(),
                pool,
            );
            Self {
                router,
                release,
                inside,
                holders: Vec::new(),
            }
        }

        async fn hold(&mut self, pool: &PgPool, count: usize) {
            let before = self.inside.load(std::sync::atomic::Ordering::SeqCst);
            for attempt in 0..count {
                let router = self.router.clone();
                let cookie = session_cookie(pool).await;
                let request = post_as("/invoices", &cookie, &format!("198.51.100.{attempt}"));
                self.holders.push(tokio::spawn(async move {
                    send(&router, request).await.status()
                }));
            }
            for _ in 0..4000 {
                if self.inside.load(std::sync::atomic::Ordering::SeqCst) == before + count {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            panic!("the uploads never got inside");
        }

        async fn fill(pool: &PgPool) -> Self {
            let mut uploads = Self::new(pool);
            uploads.hold(pool, 8).await;
            uploads
        }

        async fn let_go(self) {
            self.release.add_permits(64);
            for holder in self.holders {
                assert_eq!(holder.await.unwrap(), StatusCode::OK);
            }
        }
    }

    #[sqlx::test]
    async fn a_user_over_the_certificate_budget_gets_429_and_takes_no_slot(pool: PgPool) {
        let cookie = session_cookie(&pool).await;
        let other = session_cookie(&pool).await;
        let mut uploads = HeldUploads::new(&pool);
        uploads.release.add_permits(5);
        for attempt in 0..5 {
            let ip = format!("203.0.113.{attempt}");
            let done = send(
                &uploads.router,
                post_as("/fiscal-profile/certificate", &cookie, &ip),
            )
            .await;
            assert_eq!(done.status(), StatusCode::OK);
        }
        uploads.hold(&pool, 7).await;

        let over_budget = send(
            &uploads.router,
            post_as("/fiscal-profile/certificate", &cookie, "203.0.113.50"),
        )
        .await;
        uploads.hold(&pool, 1).await;
        let ninth = send(
            &uploads.router,
            post_as("/invoices", &other, "203.0.113.51"),
        )
        .await;

        assert_eq!(over_budget.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(ninth.status(), StatusCode::SERVICE_UNAVAILABLE);
        uploads.let_go().await;
    }

    #[sqlx::test]
    async fn a_ninth_upload_answers_busy_and_is_recorded_with_its_user(pool: PgPool) {
        let (cookie, user_id, company_id) = member_session(&pool, "owner").await;
        let uploads = HeldUploads::fill(&pool).await;

        let busy = send(
            &uploads.router,
            call(
                "POST",
                "/invoices",
                &[
                    ("cookie", cookie.as_str()),
                    ("origin", "https://app.example.com"),
                    ("x-company-id", &company_id.to_string()),
                ],
            ),
        )
        .await;

        assert_eq!(busy.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            body_of(busy).await,
            json!({ "error": {
                "code": "busy",
                "message": "Muitos arquivos sendo enviados agora. Tente novamente em instantes."
            } })
        );
        uploads.let_go().await;
        let records = request_records(&pool).await;
        let record = records
            .iter()
            .find(|record| record["status"] == 503)
            .expect("the busy answer was not recorded");
        assert_eq!(record["route"], "/invoices");
        assert_eq!(record["actor"], json!({ "kind": "user", "id": user_id }));
        assert_eq!(record["company_id"], Value::Null);
    }

    #[sqlx::test]
    async fn an_integration_key_answered_busy_is_recorded_with_its_company(pool: PgPool) {
        let key = integration_key(&pool).await;
        let uploads = HeldUploads::fill(&pool).await;

        let busy = send(
            &uploads.router,
            post_with_key("/invoices", &key, "203.0.113.9"),
        )
        .await;

        assert_eq!(busy.status(), StatusCode::SERVICE_UNAVAILABLE);
        uploads.let_go().await;
        let records = request_records(&pool).await;
        let record = records
            .iter()
            .find(|record| record["status"] == 503)
            .expect("the busy answer was not recorded");
        assert_eq!(record["actor"]["kind"], "integration");
        assert_eq!(record["company_id"], json!(company_of_the_key(&pool).await));
    }

    #[sqlx::test]
    async fn full_upload_slots_stop_nothing_but_the_two_upload_routes(pool: PgPool) {
        let cookie = session_cookie(&pool).await;
        let uploads = HeldUploads::fill(&pool).await;

        let other = send(
            &uploads.router,
            post_as("/partners", &cookie, "203.0.113.9"),
        )
        .await;
        let upload = send(
            &uploads.router,
            post_as("/invoices", &cookie, "203.0.113.9"),
        )
        .await;
        let certificate = send(
            &uploads.router,
            post_as("/fiscal-profile/certificate", &cookie, "203.0.113.9"),
        )
        .await;

        assert_eq!(other.status(), StatusCode::OK);
        assert_eq!(upload.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(certificate.status(), StatusCode::SERVICE_UNAVAILABLE);
        uploads.let_go().await;
    }

    #[sqlx::test]
    async fn the_slots_are_free_again_once_the_uploads_finish(pool: PgPool) {
        let cookie = session_cookie(&pool).await;
        let uploads = HeldUploads::fill(&pool).await;
        let router = uploads.router.clone();
        uploads.let_go().await;

        for attempt in 0..9 {
            let ip = format!("203.0.113.{attempt}");
            let again = send(&router, post_as("/invoices", &cookie, &ip)).await;
            assert_eq!(again.status(), StatusCode::OK, "{attempt}");
        }
    }

    impl HeldUploads {
        async fn hold_as(&mut self, path: &str, credential: (&str, &str), count: usize) {
            let before = self.inside.load(std::sync::atomic::Ordering::SeqCst);
            for attempt in 0..count {
                let router = self.router.clone();
                let ip = format!("198.51.100.{}", 100 + attempt);
                let request = call(
                    "POST",
                    path,
                    &[
                        credential,
                        ("origin", "https://app.example.com"),
                        ("x-forwarded-for", ip.as_str()),
                    ],
                );
                self.holders.push(tokio::spawn(async move {
                    send(&router, request).await.status()
                }));
            }
            for _ in 0..4000 {
                if self.inside.load(std::sync::atomic::Ordering::SeqCst) == before + count {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            panic!("the uploads never got inside");
        }
    }

    #[sqlx::test]
    async fn one_user_holds_two_uploads_from_any_address_and_the_third_is_busy(pool: PgPool) {
        let ana = session_cookie(&pool).await;
        let bruno = session_cookie(&pool).await;
        let mut uploads = HeldUploads::new(&pool);
        uploads
            .hold_as("/invoices", ("cookie", ana.as_str()), 2)
            .await;

        let third = send(
            &uploads.router,
            post_as("/fiscal-profile/certificate", &ana, "192.0.2.77"),
        )
        .await;
        let bruno_upload = send(&uploads.router, post_as("/partners", &bruno, "192.0.2.78")).await;
        uploads
            .hold_as("/invoices", ("cookie", bruno.as_str()), 2)
            .await;
        let bruno_third = send(&uploads.router, post_as("/invoices", &bruno, "192.0.2.78")).await;

        assert_eq!(third.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body_of(third).await["error"]["code"], "busy");
        assert_eq!(bruno_upload.status(), StatusCode::OK);
        assert_eq!(bruno_third.status(), StatusCode::SERVICE_UNAVAILABLE);
        uploads.let_go().await;
    }

    #[sqlx::test]
    async fn a_key_and_a_user_each_have_their_own_two_uploads(pool: PgPool) {
        let key = integration_key(&pool).await;
        let ana = session_cookie(&pool).await;
        let mut uploads = HeldUploads::new(&pool);
        uploads
            .hold_as("/invoices", ("authorization", key.as_str()), 2)
            .await;
        uploads
            .hold_as("/invoices", ("cookie", ana.as_str()), 2)
            .await;

        let key_third = send(
            &uploads.router,
            post_with_key("/invoices", &key, "192.0.2.77"),
        )
        .await;
        let user_third = send(&uploads.router, post_as("/invoices", &ana, "192.0.2.78")).await;

        assert_eq!(key_third.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(user_third.status(), StatusCode::SERVICE_UNAVAILABLE);
        uploads.let_go().await;
    }

    #[sqlx::test]
    async fn a_user_at_two_uploads_who_is_told_busy_keeps_the_whole_certificate_budget(
        pool: PgPool,
    ) {
        let ana = session_cookie(&pool).await;
        let mut uploads = HeldUploads::new(&pool);
        uploads
            .hold_as("/invoices", ("cookie", ana.as_str()), 2)
            .await;
        for attempt in 0..8 {
            let ip = format!("203.0.113.{attempt}");
            let busy = send(
                &uploads.router,
                post_as("/fiscal-profile/certificate", &ana, &ip),
            )
            .await;
            assert_eq!(busy.status(), StatusCode::SERVICE_UNAVAILABLE, "{attempt}");
        }
        uploads.release.add_permits(64);
        for holder in uploads.holders.drain(..) {
            assert_eq!(holder.await.unwrap(), StatusCode::OK);
        }

        for attempt in 0..5 {
            let ip = format!("203.0.113.{}", 50 + attempt);
            let done = send(
                &uploads.router,
                post_as("/fiscal-profile/certificate", &ana, &ip),
            )
            .await;
            assert_eq!(done.status(), StatusCode::OK, "{attempt}");
        }
        let sixth = send(
            &uploads.router,
            post_as("/fiscal-profile/certificate", &ana, "203.0.113.99"),
        )
        .await;
        assert_eq!(sixth.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    async fn member_of(pool: &PgPool, company_id: Uuid, number: u32) -> (String, Uuid) {
        let cookie = session_cookie(pool).await;
        let token = cookie.trim_start_matches("session=").to_string();
        let user_id = Uuid::now_v7();
        sqlx::query(
            "UPDATE auth.sessions SET user_id = $1
             WHERE token_hash = encode(sha256(convert_to($2, 'UTF8')), 'hex')",
        )
        .bind(user_id)
        .bind(&token)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO party.users (id, name, email, phone, document, confirmed_at, created_at)
             VALUES ($1, 'Membro', $2, $3, $4, now(), now())",
        )
        .bind(user_id)
        .bind(format!("membro{number}@example.com"))
        .bind(format!("+55149990{number:05}"))
        .bind(format!("{:011}", 52998224725_u64 + u64::from(number)))
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO party.members (id, company_id, user_id, role, created_at)
             VALUES ($1, $2, $3, 'owner', now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(user_id)
        .execute(pool)
        .await
        .unwrap();
        (cookie, user_id)
    }

    async fn company_row(pool: &PgPool, number: u32) -> Uuid {
        let company_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.companies (id, name, document, kind, version, created_at)
             VALUES ($1, $2, $3, 'grain_merchant', 1, now())",
        )
        .bind(company_id)
        .bind(format!("Empresa {number}"))
        .bind(
            [
                "00000000000191",
                "33000167000101",
                "60746948000112",
                "11222333000270",
            ][(number as usize) % 4],
        )
        .execute(pool)
        .await
        .unwrap();
        company_id
    }

    async fn key_of(pool: &PgPool, company_id: Uuid, number: u32) -> String {
        let key_id = Uuid::now_v7();
        let secret = format!("a-secret-only-for-these-tests-{number}");
        sqlx::query(
            "INSERT INTO auth.integration_keys
               (id, company_id, name, secret_hash, last_four, permissions, created_by, created_at)
             VALUES ($1, $2, $3, encode(sha256(convert_to($4, 'UTF8')), 'hex'), 'ests',
                     ARRAY['invoice:create'], $5, now())",
        )
        .bind(key_id)
        .bind(company_id)
        .bind(format!("Chave {number}"))
        .bind(&secret)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        format!("Bearer {key_id}.{secret}")
    }

    fn upload_as_member(path: &str, cookie: &str, company_id: Uuid, ip: &str) -> Request<Body> {
        call(
            "POST",
            path,
            &[
                ("cookie", cookie),
                ("origin", "https://app.example.com"),
                ("x-company-id", &company_id.to_string()),
                ("x-forwarded-for", ip),
            ],
        )
    }

    impl HeldUploads {
        async fn hold_requests(&mut self, requests: Vec<Request<Body>>) {
            let before = self.inside.load(std::sync::atomic::Ordering::SeqCst);
            let count = requests.len();
            for request in requests {
                let router = self.router.clone();
                self.holders.push(tokio::spawn(async move {
                    send(&router, request).await.status()
                }));
            }
            for _ in 0..4000 {
                if self.inside.load(std::sync::atomic::Ordering::SeqCst) == before + count {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            let mut finished = Vec::new();
            for holder in std::mem::take(&mut self.holders) {
                if holder.is_finished() {
                    finished.push(holder.await.unwrap());
                }
            }
            panic!("the uploads never got inside; the ones that answered: {finished:?}");
        }
    }

    #[sqlx::test]
    async fn a_company_holds_four_uploads_through_its_keys_and_members_and_no_more(pool: PgPool) {
        let (ana_cookie, _, farm) = member_session(&pool, "owner").await;
        let (bruno_cookie, _) = member_of(&pool, farm, 1).await;
        let (carla_cookie, _) = member_of(&pool, farm, 2).await;
        let key_one = key_of(&pool, farm, 1).await;
        let key_two = key_of(&pool, farm, 2).await;
        let mut uploads = HeldUploads::new(&pool);
        uploads
            .hold_requests(vec![
                upload_as_member("/invoices", &ana_cookie, farm, "198.51.100.1"),
                upload_as_member("/invoices", &ana_cookie, farm, "198.51.100.2"),
                post_with_key("/invoices", &key_one, "198.51.100.3"),
                post_with_key("/invoices", &key_one, "198.51.100.4"),
            ])
            .await;

        let bruno = send(
            &uploads.router,
            upload_as_member("/invoices", &bruno_cookie, farm, "198.51.100.5"),
        )
        .await;
        let carla_certificate = send(
            &uploads.router,
            upload_as_member(
                "/fiscal-profile/certificate",
                &carla_cookie,
                farm,
                "198.51.100.6",
            ),
        )
        .await;
        let second_key = send(
            &uploads.router,
            post_with_key("/fiscal-profile/certificate", &key_two, "198.51.100.7"),
        )
        .await;

        for refused in [bruno, carla_certificate, second_key] {
            assert_eq!(refused.status(), StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(body_of(refused).await["error"]["code"], "busy");
        }
        uploads.let_go().await;
    }

    #[sqlx::test]
    async fn three_companies_share_the_eight_with_four_at_most_each(pool: PgPool) {
        let (ana_cookie, _, farm) = member_session(&pool, "owner").await;
        let mill = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.companies (id, name, document, kind, version, created_at)
             VALUES ($1, 'Cerealista', '11222333000181', 'grain_merchant', 1, now())",
        )
        .bind(mill)
        .execute(&pool)
        .await
        .unwrap();
        let (mill_cookie, _) = member_of(&pool, mill, 3).await;
        let mill_key = key_of(&pool, mill, 3).await;
        let silo = company_row(&pool, 4).await;
        let silo_key = key_of(&pool, silo, 4).await;
        let late = company_row(&pool, 5).await;
        let late_key = key_of(&pool, late, 5).await;
        let mut uploads = HeldUploads::new(&pool);
        uploads
            .hold_requests(vec![
                upload_as_member("/invoices", &ana_cookie, farm, "198.51.100.1"),
                upload_as_member("/invoices", &ana_cookie, farm, "198.51.100.2"),
                upload_as_member("/invoices", &mill_cookie, mill, "198.51.100.11"),
                upload_as_member("/invoices", &mill_cookie, mill, "198.51.100.12"),
                post_with_key("/invoices", &mill_key, "198.51.100.13"),
                post_with_key("/invoices", &mill_key, "198.51.100.14"),
            ])
            .await;

        let mill_fifth = send(
            &uploads.router,
            post_with_key("/fiscal-profile/certificate", &mill_key, "198.51.100.15"),
        )
        .await;
        uploads
            .hold_requests(vec![
                post_with_key("/invoices", &silo_key, "198.51.100.16"),
                post_with_key("/invoices", &silo_key, "198.51.100.17"),
            ])
            .await;
        let server_full = send(
            &uploads.router,
            post_with_key("/invoices", &late_key, "198.51.100.18"),
        )
        .await;

        assert_eq!(mill_fifth.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(server_full.status(), StatusCode::SERVICE_UNAVAILABLE);
        uploads.let_go().await;
    }

    #[sqlx::test]
    async fn busy_uploads_do_not_spend_the_users_certificate_budget(pool: PgPool) {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let release = std::sync::Arc::new(tokio::sync::Semaphore::new(0));
        let entered = std::sync::Arc::new(AtomicUsize::new(0));
        let held = {
            let (release, entered) = (
                std::sync::Arc::clone(&release),
                std::sync::Arc::clone(&entered),
            );
            move || {
                let (release, entered) = (
                    std::sync::Arc::clone(&release),
                    std::sync::Arc::clone(&entered),
                );
                async move {
                    entered.fetch_add(1, Ordering::SeqCst);
                    release.acquire().await.unwrap().forget();
                    "ok"
                }
            }
        };
        let router = apply(
            Router::new().route("/fiscal-profile/certificate", post(held)),
            &config(),
            &pool,
        );
        let cookie = session_cookie(&pool).await;
        let upload = || post_as("/fiscal-profile/certificate", &cookie, "203.0.113.7");
        let holding = [
            tokio::spawn(router.clone().oneshot(upload())),
            tokio::spawn(router.clone().oneshot(upload())),
        ];
        for _ in 0..1000 {
            if entered.load(Ordering::SeqCst) == 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        assert_eq!(entered.load(Ordering::SeqCst), 2);

        for _ in 0..6 {
            let busy = send(&router, upload()).await;
            assert_eq!(busy.status(), StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(body_of(busy).await["error"]["code"], "busy");
        }
        release.add_permits(3);
        for upload in holding {
            assert_eq!(upload.await.unwrap().unwrap().status(), StatusCode::OK);
        }
        let after_the_slots_free = send(&router, upload()).await;

        assert_eq!(after_the_slots_free.status(), StatusCode::OK);
    }

    #[sqlx::test]
    async fn rejected_requests_are_recorded_too(pool: PgPool) {
        auth::migrate(&pool).await.unwrap();

        send(
            &router(&pool),
            get_with("/caller/kind", &[("cookie", "session=unknown")]),
        )
        .await;
        send(&router(&pool), get_with("/nothing/here", &[])).await;

        let records = request_records(&pool).await;
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["status"], 401);
        assert_eq!(records[0]["actor"], json!({ "kind": "anonymous" }));
        assert_eq!(records[0]["route"], "/caller/kind");
        assert_eq!(records[1]["status"], 404);
        assert_eq!(records[1]["route"], "/nothing/here");
    }

    #[sqlx::test]
    async fn the_record_keeps_at_most_512_characters_of_each_text(pool: PgPool) {
        let path = format!("/nothing/{}", "a".repeat(600));
        let uri = format!("{path}?name={}", "b".repeat(600));
        let user_agent = "c".repeat(600);

        send(
            &router(&pool),
            get_with(&uri, &[("user-agent", user_agent.as_str())]),
        )
        .await;

        let cut = |text: &str, kept: usize| format!("{}…", &text[..kept]);
        let records = request_records(&pool).await;
        assert_eq!(records[0]["route"], cut(&path, 511));
        assert_eq!(records[0]["user_agent"], cut(&user_agent, 511));
        assert_eq!(
            records[0]["params"]["query"],
            json!({ "name": cut(&"b".repeat(600), 511 - "name=".len()) })
        );
    }

    #[sqlx::test]
    async fn a_nul_character_is_recorded_as_the_replacement_character_in_a_read_and_in_a_write(
        pool: PgPool,
    ) {
        let router = router(&pool);

        let read = send(&router, get_with("/things?name=a%00b", &[])).await;
        let change = send(
            &router,
            Request::post("/things?name=a%00b")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(read.status(), StatusCode::OK);
        assert_eq!(change.status(), StatusCode::OK);
        let records = request_records(&pool).await;
        assert_eq!(records.len(), 2);
        for record in &records {
            assert_eq!(record["params"]["query"], json!({ "name": "a\u{FFFD}b" }));
        }
    }

    #[sqlx::test]
    async fn requests_stopped_by_the_rate_limit_and_the_csrf_check_are_recorded(pool: PgPool) {
        let (cookie, _, _) = member_session(&pool, "owner").await;
        let router = router(&pool);

        let forged = send(
            &router,
            change_with_cookie(&cookie, Some("https://evil.example.com")),
        )
        .await;
        for _ in 0..20 {
            send(&router, login("203.0.113.9")).await;
        }
        let limited = send(&router, login("203.0.113.9")).await;

        assert_eq!(forged.status(), StatusCode::FORBIDDEN);
        assert_eq!(limited.status(), StatusCode::TOO_MANY_REQUESTS);
        let records = request_records(&pool).await;
        let statuses: Vec<(&str, u64)> = records
            .iter()
            .map(|record| {
                (
                    record["route"].as_str().unwrap(),
                    record["status"].as_u64().unwrap(),
                )
            })
            .collect();
        assert!(statuses.contains(&("/things", 403)));
        assert!(statuses.contains(&("/auth/login", 429)));
        assert_eq!(records.len(), 22);
    }

    #[sqlx::test]
    async fn the_record_holds_neither_the_credentials_nor_the_body_nor_the_anonymized_values(
        pool: PgPool,
    ) {
        let key = integration_key(&pool).await;
        let secret = key.rsplit('.').next().unwrap().to_string();
        let cookie = session_cookie(&pool).await;
        let token = cookie.trim_start_matches("session=").to_string();

        let response = send(
            &router(&pool),
            Request::post("/things?search=Maria+Souza&document=529.982.247-25&page=3")
                .header("authorization", key.as_str())
                .header("cookie", cookie.as_str())
                .header("origin", "https://app.example.com")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "senha": "hunter2-corpo" }).to_string()))
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        let records = request_records(&pool).await;
        assert_eq!(records.len(), 1);
        assert_eq!(
            records[0]["params"]["query"],
            json!({ "search": "[anonymized]", "document": "[anonymized]", "page": "3" })
        );
        let text = records[0].to_string();
        for forbidden in [
            secret.as_str(),
            token.as_str(),
            "hunter2-corpo",
            "Maria",
            "529.982.247-25",
            "authorization",
            "cookie",
        ] {
            assert!(!text.contains(forbidden), "{forbidden}");
        }
    }

    #[sqlx::test]
    async fn a_read_fails_when_its_record_cannot_be_written_and_a_change_does_not(pool: PgPool) {
        sqlx::query("DROP TABLE outbox.events")
            .execute(&pool)
            .await
            .unwrap();

        let read = send(&router(&pool), get_with("/things", &[])).await;
        let change = send(
            &router(&pool),
            Request::post("/things").body(Body::empty()).unwrap(),
        )
        .await;

        assert_eq!(read.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(change.status(), StatusCode::OK);
    }

    #[sqlx::test]
    async fn a_view_start_is_refused_when_its_record_cannot_be_written(pool: PgPool) {
        let router = apply(
            Router::new().route(
                audit::VIEW_START_ROUTE,
                post(|| async { "viewer-token-value" }),
            ),
            &config(),
            &pool,
        );
        let view_start = || {
            Request::post("/cameras/0196f0a0-0000-7000-8000-000000000000/viewer-tokens")
                .body(Body::empty())
                .unwrap()
        };

        let recorded = send(&router, view_start()).await;
        assert_eq!(recorded.status(), StatusCode::OK);
        let records = request_records(&pool).await;
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["route"], audit::VIEW_START_ROUTE);

        sqlx::query("DROP TABLE outbox.events")
            .execute(&pool)
            .await
            .unwrap();
        let unrecorded = send(&router, view_start()).await;

        assert_eq!(unrecorded.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let bytes = to_bytes(unrecorded.into_body(), usize::MAX).await.unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("viewer-token-value"));
    }

    pub mod logs {
        use std::io;
        use std::sync::{Arc, Mutex};

        #[derive(Clone, Default)]
        pub struct Captured(Arc<Mutex<Vec<u8>>>);

        impl Captured {
            pub fn text(&self) -> String {
                String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
            }
        }

        impl io::Write for Captured {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
    }

    fn panic_call(origin: &str) -> Request<Body> {
        Request::get("/panics?cpf=12345678909")
            .header("origin", origin)
            .header("x-forwarded-for", "203.0.113.7")
            .body(Body::from("{\"secret\":\"body-secret\"}"))
            .unwrap()
    }

    #[sqlx::test]
    async fn a_panic_answers_the_internal_error_with_the_cors_headers_and_the_next_request_works(
        pool: PgPool,
    ) {
        let router = router(&pool);

        let response = send(&router, panic_call("https://app.example.com")).await;
        let status = response.status();
        let headers = response.headers().clone();
        let body = body_of(response).await;
        let next = send(&router, preflight("https://app.example.com")).await;
        let again = send(
            &router,
            Request::get("/caller").body(Body::empty()).unwrap(),
        )
        .await;

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            headers["access-control-allow-origin"],
            "https://app.example.com"
        );
        assert_eq!(headers["access-control-allow-credentials"], "true");
        assert!(headers.contains_key(request_id::HEADER));
        assert_eq!(
            body,
            json!({ "error": { "code": "internal", "message": "Erro interno. Tente novamente." } })
        );
        assert!(!body.to_string().contains(PANIC_MESSAGE));
        assert_eq!(next.status(), StatusCode::OK);
        assert_eq!(
            next.headers()["access-control-allow-origin"],
            "https://app.example.com"
        );
        assert_eq!(again.status(), StatusCode::OK);
    }

    #[sqlx::test]
    async fn a_panic_from_an_origin_that_is_not_listed_gets_no_cors_headers(pool: PgPool) {
        let response = send(&router(&pool), panic_call("https://evil.example.com")).await;

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert!(
            !response
                .headers()
                .contains_key("access-control-allow-origin")
        );
    }

    #[test]
    fn an_unexpected_error_is_logged_without_the_value_it_quotes() {
        let captured = logs::Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);

        // Same retry as the log test below.
        for _ in 0..5 {
            tracing::callsite::rebuild_interest_cache();
            let quoted = serde_json::from_str::<i32>("\"Maria\"").unwrap_err();
            let error = shared_kernel::RepositoryError::Unexpected(Box::new(quoted));
            let response = axum::response::IntoResponse::into_response(
                shared_kernel::UseCaseError::from(error),
            );
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
            if !captured.text().is_empty() {
                break;
            }
        }

        let text = captured.text();
        assert!(text.contains("error=json error Data at line 1"), "{text}");
        assert!(!text.contains("Maria"), "{text}");
    }

    #[sqlx::test]
    async fn a_panic_is_logged_once_with_its_message_and_the_request_never_with_its_input(
        pool: PgPool,
    ) {
        let captured = logs::Captured::default();
        let writer = captured.clone();
        // INFO: the `request` span that carries the request id, the method and the route is INFO.
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::INFO)
            .with_writer(move || writer.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let router = router(&pool);

        // Tests on other threads can cache a callsite's interest before this subscriber exists
        // (as in the S3 gateway's log test): retry until the line shows, then count that request's.
        let mut lines = Vec::new();
        for _ in 0..5 {
            tracing::callsite::rebuild_interest_cache();
            let response = send(&router, panic_call("https://app.example.com")).await;
            let request_id = response.headers()[request_id::HEADER]
                .to_str()
                .unwrap()
                .to_string();
            lines = captured
                .text()
                .lines()
                .filter(|line| {
                    line.contains("the request panicked")
                        && line.contains(&format!("request_id={request_id}"))
                })
                .map(str::to_string)
                .collect();
            if !lines.is_empty() {
                break;
            }
        }

        assert_eq!(lines.len(), 1, "{}", captured.text());
        let line = &lines[0];
        assert!(line.contains("ERROR"), "{line}");
        assert!(line.contains("method=GET"), "{line}");
        assert!(line.contains("route=/panics"), "{line}");
        assert!(line.contains(&format!("panic={PANIC_MESSAGE}")), "{line}");
        for leaked in [
            "12345678909",
            "cpf",
            "body-secret",
            "203.0.113.7",
            "app.example.com",
        ] {
            assert!(!line.contains(leaked), "{leaked} in {line}");
        }
    }

    #[sqlx::test]
    async fn a_panic_is_recorded_as_a_request_handled_with_status_500(pool: PgPool) {
        let response = send(&router(&pool), panic_call("https://app.example.com")).await;
        let request_id = response.headers()[request_id::HEADER]
            .to_str()
            .unwrap()
            .to_string();

        let records = request_records(&pool).await;

        assert_eq!(records.len(), 1, "{records:?}");
        assert_eq!(records[0]["request_id"], request_id.as_str());
        assert_eq!(records[0]["route"], "/panics");
        assert_eq!(records[0]["status"], 500);
        assert!(!records[0].to_string().contains(PANIC_MESSAGE));
    }

    #[sqlx::test]
    async fn a_panic_on_the_internal_listener_answers_500_and_is_recorded_with_status_500(
        pool: PgPool,
    ) {
        use base64::Engine;
        use base64::engine::general_purpose::STANDARD;

        let secret = "a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4";
        let media = MediaConfig {
            internal_bind_address: "127.0.0.1:0".parse().unwrap(),
            auth_secret: secret.to_string(),
            settings: monitoring::MediaSettings::new(
                "https://media.example.com",
                "rtmp://media.example.com:1935",
                &"c".repeat(64),
                &"b".repeat(64),
                false,
                None,
            )
            .unwrap(),
            api_url: "http://100.64.0.1:9997".to_string(),
            proxy_url: None,
            alert_url: None,
            auth_alert_per_minute: 600,
        };
        let internal = apply_internal(
            Router::new().route("/panics", post(panics)),
            &pool,
            &media,
            None,
        );
        let authorization = format!(
            "Basic {}",
            STANDARD.encode(format!("{}:{secret}", service_auth::MEDIA_USER))
        );

        let response = send(
            &internal,
            Request::post("/panics")
                .header("authorization", authorization)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        let request_id = response.headers()[request_id::HEADER]
            .to_str()
            .unwrap()
            .to_string();
        let status = response.status();
        let body = body_of(response).await;
        let records = request_records(&pool).await;

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(!body.to_string().contains(PANIC_MESSAGE));
        assert_eq!(records.len(), 1, "{records:?}");
        assert_eq!(records[0]["request_id"], request_id.as_str());
        assert_eq!(records[0]["route"], "/panics");
        assert_eq!(records[0]["status"], 500);
        assert!(!records[0].to_string().contains(PANIC_MESSAGE));
    }

    /// QA (fix-catch-panic): what the panic catcher must not change, and what a panic in the
    /// middle of an authenticated write leaves behind.
    mod qa_catch_panic {
        use axum::extract::State;

        use super::*;

        const ORIGIN: &str = "https://app.example.com";
        const ROLLED_BACK: &str = "qa-rolled-back-write";
        const COMMITTED_THEN_PANICKED: &str = "qa-committed-then-panicked";
        const COMMITTED: &str = "qa-committed-write";

        async fn write(
            tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
            actor: &Actor,
            marker: &str,
        ) {
            sqlx::query(
                "INSERT INTO outbox.events (id, event_type, payload)
                 VALUES ($1, 'ActionPerformed', $2)",
            )
            .bind(Uuid::now_v7())
            .bind(json!({ "payload": { "marker": marker, "company_id": actor.company_id() } }))
            .execute(&mut **tx)
            .await
            .unwrap();
        }

        /// A use case that writes its first row (and its audit event) in the transaction and then
        /// panics before `commit`, the way the unit of work's `pool.begin()`/`tx.commit()` runs.
        async fn panics_mid_write(State(pool): State<PgPool>, actor: Actor) -> &'static str {
            let mut tx = pool.begin().await.unwrap();
            write(&mut tx, &actor, ROLLED_BACK).await;
            panic!("qa: the use case failed after its first write");
        }

        async fn panics_after_commit(State(pool): State<PgPool>, actor: Actor) -> &'static str {
            let mut tx = pool.begin().await.unwrap();
            write(&mut tx, &actor, COMMITTED_THEN_PANICKED).await;
            tx.commit().await.unwrap();
            panic!("qa: the response failed after the commit");
        }

        async fn writes(State(pool): State<PgPool>, actor: Actor) -> &'static str {
            let mut tx = pool.begin().await.unwrap();
            write(&mut tx, &actor, COMMITTED).await;
            tx.commit().await.unwrap();
            "ok"
        }

        async fn panics_with_a_value() -> &'static str {
            std::panic::panic_any(42_u32)
        }

        fn qa_router(pool: &PgPool) -> Router {
            apply(
                Router::new()
                    .route("/qa/panics-mid-write", post(panics_mid_write))
                    .route("/qa/panics-after-commit", post(panics_after_commit))
                    .route("/qa/writes", post(writes))
                    .route("/qa/panics-with-a-value", get(panics_with_a_value))
                    .route("/caller/kind", get(caller_kind_json))
                    .route("/things", post(|| async { "ok" }).get(|| async { "ok" }))
                    .fallback(not_found)
                    .with_state(pool.clone()),
                &config(),
                pool,
            )
        }

        fn post_as_member(path: &str, cookie: &str, company_id: Uuid) -> Request<Body> {
            Request::post(path)
                .header("cookie", cookie)
                .header("origin", ORIGIN)
                .header("x-company-id", company_id.to_string())
                .body(Body::empty())
                .unwrap()
        }

        async fn events_with(pool: &PgPool, marker: &str) -> i64 {
            sqlx::query_scalar(
                "SELECT count(*) FROM outbox.events
                 WHERE event_type = 'ActionPerformed' AND payload->'payload'->>'marker' = $1",
            )
            .bind(marker)
            .fetch_one(pool)
            .await
            .unwrap()
        }

        fn assert_internal(status: StatusCode, headers: &axum::http::HeaderMap, body: &Value) {
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
            assert_eq!(headers["access-control-allow-origin"], ORIGIN);
            assert_eq!(headers["access-control-allow-credentials"], "true");
            assert!(headers.contains_key(request_id::HEADER));
            assert_eq!(
                *body,
                json!({ "error": { "code": "internal", "message": "Erro interno. Tente novamente." } })
            );
        }

        #[sqlx::test]
        async fn qa_a_panic_inside_an_authenticated_write_commits_nothing_and_leaks_no_connection(
            pool: PgPool,
        ) {
            let (cookie, user_id, company_id) = member_session(&pool, "owner").await;
            let router = qa_router(&pool);

            // More panics than the test pool has connections: a transaction left open by the
            // unwinding handler would exhaust the pool and hang the write below.
            let mut request_ids = Vec::new();
            for _ in 0..12 {
                let response = send(
                    &router,
                    post_as_member("/qa/panics-mid-write", &cookie, company_id),
                )
                .await;
                let (status, headers) = (response.status(), response.headers().clone());
                let body = body_of(response).await;
                assert_internal(status, &headers, &body);
                assert!(!body.to_string().contains("qa:"));
                request_ids.push(headers[request_id::HEADER].to_str().unwrap().to_string());
            }
            let next = tokio::time::timeout(
                std::time::Duration::from_secs(30),
                send(&router, post_as_member("/qa/writes", &cookie, company_id)),
            )
            .await
            .expect("the pool still serves a write after the panics");

            assert_eq!(next.status(), StatusCode::OK);
            assert_eq!(events_with(&pool, ROLLED_BACK).await, 0);
            assert_eq!(events_with(&pool, COMMITTED).await, 1);
            let records = request_records(&pool).await;
            assert_eq!(records.len(), 13, "{records:?}");
            for (record, request_id) in records.iter().zip(&request_ids) {
                assert_eq!(record["request_id"], request_id.as_str());
                assert_eq!(record["route"], "/qa/panics-mid-write");
                assert_eq!(record["method"], "POST");
                assert_eq!(record["status"], 500);
                assert_eq!(record["actor"], json!({ "kind": "user", "id": user_id }));
                assert_eq!(record["company_id"], json!(company_id));
                assert!(!record.to_string().contains("qa:"));
            }
            assert_eq!(records[12]["status"], 200);
        }

        #[sqlx::test]
        async fn qa_a_panic_after_the_commit_keeps_the_committed_write_and_answers_500(
            pool: PgPool,
        ) {
            let (cookie, _, company_id) = member_session(&pool, "owner").await;

            let response = send(
                &qa_router(&pool),
                post_as_member("/qa/panics-after-commit", &cookie, company_id),
            )
            .await;
            let (status, headers) = (response.status(), response.headers().clone());
            let body = body_of(response).await;

            // The catcher does not undo a commit: the client sees 500 for a write that happened.
            assert_internal(status, &headers, &body);
            assert_eq!(events_with(&pool, COMMITTED_THEN_PANICKED).await, 1);
            let records = request_records(&pool).await;
            assert_eq!(records.len(), 1);
            assert_eq!(records[0]["status"], 500);
        }

        #[sqlx::test]
        async fn qa_a_panic_without_a_text_payload_answers_the_same_internal_error(pool: PgPool) {
            let response = send(
                &qa_router(&pool),
                get_with("/qa/panics-with-a-value", &[("origin", ORIGIN)]),
            )
            .await;
            let (status, headers) = (response.status(), response.headers().clone());

            assert_internal(status, &headers, &body_of(response).await);
        }

        #[sqlx::test]
        async fn qa_a_preflight_a_404_and_a_401_answer_as_before_the_catcher(pool: PgPool) {
            auth::migrate(&pool).await.unwrap();
            let router = qa_router(&pool);

            let preflight = send(&router, preflight(ORIGIN)).await;
            let missing = send(&router, get_with("/nothing", &[("origin", ORIGIN)])).await;
            let unauthenticated = send(
                &router,
                get_with(
                    "/caller/kind",
                    &[("origin", ORIGIN), ("cookie", "session=expired-or-unknown")],
                ),
            )
            .await;

            assert_eq!(preflight.status(), StatusCode::OK);
            assert_eq!(preflight.headers()["access-control-allow-origin"], ORIGIN);
            assert_eq!(
                preflight.headers()["access-control-allow-credentials"],
                "true"
            );
            let methods = preflight.headers()["access-control-allow-methods"]
                .to_str()
                .unwrap()
                .to_string();
            assert!(methods.contains("POST"), "{methods}");
            assert!(
                to_bytes(preflight.into_body(), usize::MAX)
                    .await
                    .unwrap()
                    .is_empty()
            );

            assert_eq!(missing.status(), StatusCode::NOT_FOUND);
            assert_eq!(missing.headers()["access-control-allow-origin"], ORIGIN);
            assert!(missing.headers().contains_key(request_id::HEADER));
            assert_eq!(
                body_of(missing).await,
                json!({ "error": { "code": "route_not_found", "message": "Endereço não encontrado." } })
            );

            assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);
            assert_eq!(
                unauthenticated.headers()["access-control-allow-origin"],
                ORIGIN
            );
            assert!(unauthenticated.headers().contains_key(request_id::HEADER));
            assert!(
                unauthenticated.headers()["set-cookie"]
                    .to_str()
                    .unwrap()
                    .starts_with("session=;")
            );
            assert_eq!(
                body_of(unauthenticated).await["error"]["code"],
                "unauthenticated"
            );

            let records = request_records(&pool).await;
            let answered: Vec<(&Value, &Value)> = records
                .iter()
                .filter(|record| record["method"] == "GET")
                .map(|record| (&record["route"], &record["status"]))
                .collect();
            assert_eq!(
                answered,
                [
                    (&json!("/nothing"), &json!(404)),
                    (&json!("/caller/kind"), &json!(401))
                ],
                "{records:?}"
            );
            assert!(records.iter().all(|record| record["status"] != 500));
        }
    }
}
