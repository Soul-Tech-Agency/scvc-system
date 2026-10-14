mod caller;
mod client_ip;
mod cors;
mod csrf;
mod rate_limit;
mod request_id;

use axum::Router;
use axum::middleware::{from_fn, from_fn_with_state};

use crate::config::Config;

pub fn apply(router: Router, config: &Config) -> Router {
    router
        .layer(from_fn(caller::identify))
        .layer(from_fn_with_state(
            csrf::Csrf::new(&config.allowed_origins),
            csrf::check,
        ))
        .layer(from_fn_with_state(
            rate_limit::RateLimit::new(config.client_ip_header),
            rate_limit::limit,
        ))
        .layer(cors::layer(&config.allowed_origins))
        .layer(from_fn(request_id::assign))
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::http::{HeaderValue, Request, StatusCode};
    use axum::response::{IntoResponse, Response};
    use axum::routing::{get, post};
    use serde_json::{Value, json};
    use shared_kernel::{Caller, CallerKind, UseCaseError};
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;
    use crate::config::{ClientIpHeader, Environment};

    fn config() -> Config {
        Config {
            database_url: String::new(),
            bind_address: "127.0.0.1:0".parse().unwrap(),
            environment: Environment::Production,
            allowed_origins: vec![HeaderValue::from_static("https://app.example.com")],
            client_ip_header: ClientIpHeader::XForwardedFor,
        }
    }

    async fn caller_kind(caller: Caller) -> String {
        match caller.kind() {
            CallerKind::Anonymous => "anonymous".to_string(),
            _ => "other".to_string(),
        }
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

    fn router() -> Router {
        apply(
            Router::new()
                .route("/auth/login", post(|| async { "ok" }))
                .route("/things", post(|| async { "ok" }).get(|| async { "ok" }))
                .route("/caller", get(caller_kind))
                .route("/caller/request-id", get(caller_request_id))
                .fallback(not_found),
            &config(),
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

    #[tokio::test]
    async fn every_response_carries_a_new_v7_request_id() {
        let router = router();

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

    #[tokio::test]
    async fn the_request_id_ignores_the_one_sent_by_the_client() {
        let sent = Uuid::now_v7().to_string();

        let response = send(
            &router(),
            Request::get("/things")
                .header("x-request-id", &sent)
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_ne!(response.headers()["x-request-id"], sent.as_str());
    }

    #[tokio::test]
    async fn the_caller_carries_the_request_id_of_the_response() {
        let response = send(
            &router(),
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

    #[tokio::test]
    async fn every_request_is_anonymous_until_authentication_exists() {
        let response = send(
            &router(),
            Request::get("/caller").body(Body::empty()).unwrap(),
        )
        .await;

        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(bytes, "anonymous");
    }

    #[tokio::test]
    async fn the_caller_is_copied_to_the_response() {
        let response = send(
            &router(),
            Request::get("/things").body(Body::empty()).unwrap(),
        )
        .await;

        assert_eq!(
            response.extensions().get::<Caller>().map(Caller::kind),
            Some(&CallerKind::Anonymous)
        );
    }

    #[tokio::test]
    async fn an_unknown_route_answers_not_found_with_the_error_body() {
        let response = send(
            &router(),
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

    #[tokio::test]
    async fn auth_routes_answer_429_after_twenty_requests_per_minute() {
        let router = router();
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

    #[tokio::test]
    async fn the_auth_limit_is_per_ip() {
        let router = router();
        for _ in 0..20 {
            send(&router, login("203.0.113.7")).await;
        }

        assert_eq!(
            send(&router, login("198.51.100.4")).await.status(),
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn other_routes_are_not_rate_limited() {
        let router = router();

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

    fn change_with_cookie(origin: Option<&str>) -> Request<Body> {
        let mut builder = Request::post("/things").header("cookie", "session=abc");
        if let Some(origin) = origin {
            builder = builder.header("origin", origin);
        }
        builder.body(Body::empty()).unwrap()
    }

    #[tokio::test]
    async fn a_change_with_the_cookie_and_an_allowed_origin_passes() {
        let response = send(
            &router(),
            change_with_cookie(Some("https://app.example.com")),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn a_change_with_the_cookie_from_another_origin_is_forbidden() {
        let response = send(
            &router(),
            change_with_cookie(Some("https://evil.example.com")),
        )
        .await;

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            body_of(response).await,
            json!({ "error": { "code": "forbidden", "message": "Você não tem permissão para esta ação." } })
        );
    }

    #[tokio::test]
    async fn a_change_with_the_cookie_without_origin_is_forbidden() {
        let response = send(&router(), change_with_cookie(None)).await;

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn a_change_without_the_cookie_skips_the_csrf_check() {
        let response = send(
            &router(),
            Request::post("/things")
                .header("origin", "https://evil.example.com")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn a_read_with_the_cookie_skips_the_csrf_check() {
        let response = send(
            &router(),
            Request::get("/things")
                .header("cookie", "session=abc")
                .header("origin", "https://evil.example.com")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    fn router_with(client_ip_header: ClientIpHeader) -> Router {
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
                .fallback(not_found),
            &Config {
                client_ip_header,
                ..config()
            },
        )
    }

    fn call(method: &str, path: &str, headers: &[(&str, &str)]) -> Request<Body> {
        let mut builder = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        builder.body(Body::empty()).unwrap()
    }

    #[tokio::test]
    async fn the_exact_auth_path_is_rate_limited_like_the_routes_under_it() {
        let router = router_with(ClientIpHeader::XForwardedFor);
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

    #[tokio::test]
    async fn paths_that_only_start_with_auth_are_not_rate_limited() {
        let router = router_with(ClientIpHeader::XForwardedFor);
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

    #[tokio::test]
    async fn the_auth_budget_is_shared_by_every_route_under_auth() {
        let router = router_with(ClientIpHeader::XForwardedFor);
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

    #[tokio::test]
    async fn sign_up_answers_429_after_twenty_requests_per_minute() {
        let router = router_with(ClientIpHeader::XForwardedFor);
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

    #[tokio::test]
    async fn sign_up_shares_the_auth_budget() {
        let router = router_with(ClientIpHeader::XForwardedFor);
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

    #[tokio::test]
    async fn only_the_sign_up_is_limited_on_users() {
        let router = router_with(ClientIpHeader::XForwardedFor);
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

    #[tokio::test]
    async fn the_auth_limit_does_not_block_other_routes_of_the_same_ip() {
        let router = router_with(ClientIpHeader::XForwardedFor);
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

    #[tokio::test]
    async fn the_first_address_of_x_forwarded_for_is_the_one_counted() {
        let router = router_with(ClientIpHeader::XForwardedFor);
        for hop in 0..20 {
            let chain = format!("203.0.113.7, 10.0.0.{hop}");
            send(
                &router,
                call(
                    "POST",
                    "/auth/login",
                    &[("x-forwarded-for", chain.as_str())],
                ),
            )
            .await;
        }

        let response = send(
            &router,
            call(
                "POST",
                "/auth/login",
                &[("x-forwarded-for", "203.0.113.7, 10.0.0.99")],
            ),
        )
        .await;

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn behind_cloudflare_a_forged_x_forwarded_for_does_not_dodge_the_limit() {
        let router = router_with(ClientIpHeader::CfConnectingIp);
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

    #[tokio::test]
    async fn every_method_that_changes_data_needs_an_allowed_origin_with_the_cookie() {
        let router = router_with(ClientIpHeader::XForwardedFor);
        let headers = [
            ("cookie", "session=abc"),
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

    #[tokio::test]
    async fn every_method_that_changes_data_passes_with_the_cookie_and_an_allowed_origin() {
        let router = router_with(ClientIpHeader::XForwardedFor);
        let headers = [
            ("cookie", "theme=dark; session=abc"),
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

    #[tokio::test]
    async fn a_change_with_a_bearer_key_and_no_cookie_skips_the_csrf_check() {
        let router = router_with(ClientIpHeader::XForwardedFor);

        let response = send(
            &router,
            call(
                "POST",
                "/things",
                &[
                    ("authorization", "Bearer key"),
                    ("origin", "https://evil.example.com"),
                ],
            ),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn a_cookie_that_only_looks_like_the_session_does_not_trigger_the_csrf_check() {
        let router = router_with(ClientIpHeader::XForwardedFor);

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

    #[tokio::test]
    async fn the_origin_must_match_exactly() {
        let router = router_with(ClientIpHeader::XForwardedFor);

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
                    &[("cookie", "session=abc"), ("origin", origin)],
                ),
            )
            .await;

            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{origin}");
        }
    }

    #[tokio::test]
    async fn the_rate_limit_runs_before_the_csrf_check() {
        let router = router_with(ClientIpHeader::XForwardedFor);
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

    #[tokio::test]
    async fn a_preflight_does_not_use_up_the_auth_budget() {
        let router = router_with(ClientIpHeader::XForwardedFor);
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

    #[tokio::test]
    async fn rejected_responses_still_carry_the_cors_headers_of_a_listed_origin() {
        let router = router_with(ClientIpHeader::XForwardedFor);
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

    #[tokio::test]
    async fn cors_allows_only_the_documented_headers_and_methods() {
        let response = send(&router(), preflight("https://app.example.com")).await;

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

    #[tokio::test]
    async fn cors_allows_a_listed_origin_with_credentials() {
        let response = send(&router(), preflight("https://app.example.com")).await;

        assert_eq!(
            response.headers()["access-control-allow-origin"],
            "https://app.example.com"
        );
        assert_eq!(
            response.headers()["access-control-allow-credentials"],
            "true"
        );
    }

    #[tokio::test]
    async fn cors_ignores_an_origin_that_is_not_listed() {
        let response = send(&router(), preflight("https://evil.example.com")).await;

        assert!(
            !response
                .headers()
                .contains_key("access-control-allow-origin")
        );
    }

    #[tokio::test]
    async fn cors_exposes_the_request_id() {
        let response = send(
            &router(),
            Request::get("/things")
                .header("origin", "https://app.example.com")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(
            response.headers()["access-control-expose-headers"],
            "x-request-id"
        );
    }
}
