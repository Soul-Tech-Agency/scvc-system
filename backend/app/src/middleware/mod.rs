mod audit;
mod authentication;
mod caller;
mod client_ip;
pub mod company_kind;
mod cors;
mod csrf;
mod rate_limit;
mod request_id;
mod response_headers;
mod timeout;
mod user_rate_limit;

use axum::Router;
use axum::middleware::{from_fn, from_fn_with_state};
use sqlx::PgPool;

use crate::config::{Config, Environment};

pub fn apply(router: Router, config: &Config, pool: &PgPool) -> Router {
    router
        .layer(from_fn_with_state(
            user_rate_limit::UserRateLimit::new(),
            user_rate_limit::limit,
        ))
        .layer(from_fn_with_state(
            caller::Identify::new(pool.clone(), config.client_ip()),
            caller::identify,
        ))
        .layer(from_fn_with_state(
            csrf::Csrf::new(&config.allowed_origins),
            csrf::check,
        ))
        .layer(from_fn_with_state(
            pool.clone(),
            authentication::authenticate,
        ))
        .layer(from_fn_with_state(
            rate_limit::RateLimit::new(config.client_ip()),
            rate_limit::limit,
        ))
        .layer(from_fn_with_state(timeout::Timeouts::new(), timeout::limit))
        .layer(cors::layer(&config.allowed_origins))
        .layer(from_fn_with_state(
            audit::Audit::new(pool.clone(), config.client_ip()),
            audit::record,
        ))
        .layer(from_fn(request_id::assign))
}

pub fn secure_responses(router: Router, environment: Environment) -> Router {
    router.layer(from_fn_with_state(
        response_headers::ResponseHeaders::new(environment),
        response_headers::set,
    ))
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::http::{HeaderValue, Request, StatusCode};
    use axum::response::{IntoResponse, Response};
    use axum::routing::{get, post};
    use serde_json::{Value, json};
    use shared_kernel::{Actor, Caller, CallerKind, UseCaseError};
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;
    use crate::config::{ClientIpHeader, Environment};

    fn config() -> Config {
        Config {
            database_url: String::new(),
            database_max_connections: 20,
            bind_address: "127.0.0.1:0".parse().unwrap(),
            environment: Environment::Production,
            allowed_origins: vec![HeaderValue::from_static("https://app.example.com")],
            client_ip_header: ClientIpHeader::XForwardedFor,
            trusted_proxy_hops: 1,
            auth: auth::Settings {
                code_secret: auth::CodeSecret::new(&[7; 32]).unwrap(),
                log_codes: false,
            },
            notification: notification::Settings {
                app_name: "Safra".to_string(),
            },
            messaging: crate::config::Messaging::Log,
            certificate_key: [7; 32],
            file_storage: crate::config::FileStorageSettings::Local,
        }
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

    async fn not_found() -> Response {
        UseCaseError::NotFound("route").into_response()
    }

    fn router(pool: &PgPool) -> Router {
        apply(
            Router::new()
                .route("/auth/login", post(|| async { "ok" }))
                .route("/things", post(|| async { "ok" }).get(|| async { "ok" }))
                .route("/caller", get(caller_kind))
                .route("/caller/kind", get(caller_kind_json))
                .route("/actor", get(actor_of))
                .route("/caller/request-id", get(caller_request_id))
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
    async fn an_unknown_route_answers_not_found_with_the_error_body(pool: PgPool) {
        let response = send(
            &router(&pool),
            Request::get("/nothing").body(Body::empty()).unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert!(response.headers().contains_key("x-request-id"));
        assert_eq!(
            body_of(response).await,
            json!({ "error": { "code": "not_found", "message": "Registro não encontrado." } })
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

    #[sqlx::test]
    async fn behind_cloudflare_a_forged_x_forwarded_for_does_not_dodge_the_limit(pool: PgPool) {
        let router = router_with(&pool, ClientIpHeader::CfConnectingIp);
        for attempt in 0..20 {
            let forged = format!("198.51.100.{attempt}");
            let response = send(
                &router,
                call(
                    "POST",
                    "/auth/login",
                    &[
                        ("cf-connecting-ip", "203.0.113.7"),
                        ("x-forwarded-for", forged.as_str()),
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
        for header in ["content-type", "authorization", "x-company-id"] {
            assert!(headers.contains(header), "{header}");
        }
        assert!(!headers.contains('*'));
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
}
