use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use shared_kernel::http::{ErrorBody, error_response};
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use utoipa::ToSchema;
use utoipa_scalar::{Scalar, Servable};

use crate::config::{Config, Environment};
use crate::middleware;

#[derive(Serialize, ToSchema)]
pub struct HealthBody {
    data: HealthData,
}

#[derive(Serialize, ToSchema)]
pub struct HealthData {
    #[schema(example = "ok")]
    status: String,
}

#[utoipa::path(
    get,
    path = "/health",
    tag = "app",
    responses(
        (status = 200, description = "The API and its database answer", body = HealthBody),
        (status = 500, description = "The database does not answer", body = ErrorBody),
    )
)]
pub async fn health(State(pool): State<PgPool>) -> Result<Json<HealthBody>, UseCaseError> {
    sqlx::query("SELECT 1")
        .execute(&pool)
        .await
        .map_err(RepositoryError::from)?;

    Ok(Json(HealthBody {
        data: HealthData {
            status: "ok".to_string(),
        },
    }))
}

async fn not_found() -> Response {
    UseCaseError::NotFound("route").into_response()
}

async fn method_not_allowed() -> Response {
    error_response(
        StatusCode::METHOD_NOT_ALLOWED,
        "method_not_allowed",
        "Método não permitido.",
    )
}

fn permission_catalog() -> Arc<[&'static str]> {
    party::PERMISSIONS.iter().copied().collect()
}

fn api_routes(pool: PgPool) -> Router {
    Router::new().merge(party::router(pool, permission_catalog()))
}

fn api(routes: Router, config: &Config) -> Router {
    middleware::apply(
        routes
            .fallback(not_found)
            .method_not_allowed_fallback(method_not_allowed),
        config,
    )
}

pub fn build(pool: PgPool, config: &Config, spec: utoipa::openapi::OpenApi) -> Router {
    let api = api(api_routes(pool.clone()), config);
    let router = Router::new().route("/health", get(health)).with_state(pool);

    let router = match config.environment {
        Environment::Development => {
            let document = Json(spec.clone());
            router
                .route(
                    "/openapi.json",
                    get(move || {
                        let document = document.clone();
                        async move { document }
                    }),
                )
                .merge(Scalar::with_url("/docs", spec))
        }
        Environment::Production => router,
    };

    router
        .method_not_allowed_fallback(method_not_allowed)
        .merge(api)
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::http::{HeaderValue, Request, StatusCode};
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;
    use crate::config::ClientIpHeader;
    use crate::openapi;

    fn config(environment: Environment) -> Config {
        Config {
            database_url: String::new(),
            bind_address: "127.0.0.1:0".parse().unwrap(),
            environment,
            allowed_origins: vec![HeaderValue::from_static("https://app.example.com")],
            client_ip_header: ClientIpHeader::XForwardedFor,
        }
    }

    async fn get_path(router: Router, path: &str) -> Response {
        router
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    async fn body_of(response: Response) -> Value {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[sqlx::test]
    async fn health_answers_200_when_the_database_answers(pool: PgPool) {
        let router = build(pool, &config(Environment::Production), openapi::spec());

        let response = get_path(router, "/health").await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            body_of(response).await,
            json!({ "data": { "status": "ok" } })
        );
    }

    #[sqlx::test]
    async fn health_sits_outside_the_middleware(pool: PgPool) {
        let router = build(pool, &config(Environment::Production), openapi::spec());

        let response = get_path(router, "/health").await;

        assert!(!response.headers().contains_key("x-request-id"));
    }

    #[sqlx::test]
    async fn health_answers_500_when_the_database_does_not_answer(pool: PgPool) {
        let router = build(
            pool.clone(),
            &config(Environment::Production),
            openapi::spec(),
        );
        pool.close().await;

        let response = get_path(router, "/health").await;

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            body_of(response).await,
            json!({ "error": { "code": "internal", "message": "Erro interno. Tente novamente." } })
        );
    }

    #[sqlx::test]
    async fn an_unknown_route_goes_through_the_middleware(pool: PgPool) {
        let router = build(pool, &config(Environment::Production), openapi::spec());

        let response = get_path(router, "/nothing-here").await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert!(response.headers().contains_key("x-request-id"));
        assert_eq!(body_of(response).await["error"]["code"], "not_found");
    }

    #[sqlx::test]
    async fn the_health_response_is_json(pool: PgPool) {
        let router = build(pool, &config(Environment::Production), openapi::spec());

        let response = get_path(router, "/health").await;

        assert_eq!(response.headers()["content-type"], "application/json");
    }

    #[sqlx::test]
    async fn health_needs_no_credentials_and_ignores_cookies_and_origins(pool: PgPool) {
        let router = build(pool, &config(Environment::Production), openapi::spec());

        let response = router
            .oneshot(
                Request::get("/health")
                    .header("cookie", "session=invalid")
                    .header("origin", "https://evil.example.com")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            !response
                .headers()
                .contains_key("access-control-allow-origin")
        );
    }

    #[sqlx::test]
    async fn unknown_routes_under_auth_are_rate_limited_before_they_are_not_found(pool: PgPool) {
        let router = build(pool, &config(Environment::Production), openapi::spec());
        let request = || {
            Request::post("/auth/login")
                .header("x-forwarded-for", "203.0.113.7")
                .body(Body::empty())
                .unwrap()
        };
        for _ in 0..20 {
            let response = router.clone().oneshot(request()).await.unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
        }

        let response = router.oneshot(request()).await.unwrap();

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            body_of(response).await["error"]["code"],
            "too_many_requests"
        );
    }

    #[sqlx::test]
    async fn development_serves_the_spec_and_the_reference(pool: PgPool) {
        let router = build(pool, &config(Environment::Development), openapi::spec());

        let spec = get_path(router.clone(), "/openapi.json").await;
        let docs = get_path(router, "/docs").await;

        assert_eq!(spec.status(), StatusCode::OK);
        assert!(!spec.headers().contains_key("x-request-id"));
        assert_eq!(body_of(spec).await["info"]["title"], "Management API");
        assert_eq!(docs.status(), StatusCode::OK);
    }

    #[sqlx::test]
    async fn production_serves_neither_the_spec_nor_the_reference(pool: PgPool) {
        let router = build(pool, &config(Environment::Production), openapi::spec());

        assert_eq!(
            get_path(router.clone(), "/openapi.json").await.status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            get_path(router, "/docs").await.status(),
            StatusCode::NOT_FOUND
        );
    }

    fn method_not_allowed_body() -> Value {
        json!({ "error": { "code": "method_not_allowed", "message": "Método não permitido." } })
    }

    #[tokio::test]
    async fn a_wrong_method_on_an_api_route_answers_405_with_the_error_body() {
        let router = api(
            Router::new().route("/things", get(|| async { "ok" })),
            &config(Environment::Production),
        );

        let response = router
            .oneshot(Request::post("/things").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert!(response.headers().contains_key("x-request-id"));
        assert!(response.headers().contains_key("allow"));
        assert_eq!(body_of(response).await, method_not_allowed_body());
    }

    #[sqlx::test]
    async fn a_wrong_method_on_health_answers_405_with_the_error_body(pool: PgPool) {
        let router = build(pool, &config(Environment::Production), openapi::spec());

        let response = router
            .oneshot(Request::post("/health").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(body_of(response).await, method_not_allowed_body());
    }

    fn sign_up_request(email: &str, phone: &str, document: &str) -> Request<Body> {
        Request::post("/users")
            .header("content-type", "application/json")
            .body(Body::from(
                json!({
                    "name": "Dora",
                    "email": email,
                    "phone": phone,
                    "document": document,
                    "confirmation_channel": "whatsapp"
                })
                .to_string(),
            ))
            .unwrap()
    }

    #[sqlx::test]
    async fn the_sign_up_route_of_party_is_mounted_behind_the_middleware(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let router = build(
            pool.clone(),
            &config(Environment::Production),
            openapi::spec(),
        );

        let response = router
            .oneshot(sign_up_request(
                "dora@example.com",
                "(14) 95555-5555",
                "390.533.447-05",
            ))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::CREATED);
        assert!(response.headers().contains_key("x-request-id"));
        let body = body_of(response).await;
        assert_eq!(body["data"]["email"], "dora@example.com");
        assert!(body["data"]["confirmed_at"].is_null());
        let events: Vec<String> =
            sqlx::query_scalar("SELECT event_type FROM outbox.events ORDER BY event_type")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(events, ["ActionPerformed", "UserRegistered"]);
    }

    #[sqlx::test]
    async fn a_second_sign_up_with_the_same_email_answers_409_through_the_app(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let router = build(
            pool.clone(),
            &config(Environment::Production),
            openapi::spec(),
        );
        router
            .clone()
            .oneshot(sign_up_request(
                "dora@example.com",
                "(14) 95555-5555",
                "390.533.447-05",
            ))
            .await
            .unwrap();

        let response = router
            .oneshot(sign_up_request(
                "dora@example.com",
                "(14) 94444-4444",
                "529.982.247-25",
            ))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(body_of(response).await["error"]["code"], "email_in_use");
    }

    #[sqlx::test]
    async fn the_other_party_routes_answer_401_to_an_anonymous_request(pool: PgPool) {
        party::migrate(&pool).await.unwrap();

        for path in ["/me", "/companies", "/company", "/members", "/partners"] {
            let router = build(
                pool.clone(),
                &config(Environment::Production),
                openapi::spec(),
            );

            let response = get_path(router, path).await;

            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
            assert!(response.headers().contains_key("x-request-id"), "{path}");
            assert_eq!(body_of(response).await["error"]["code"], "unauthenticated");
        }
    }

    #[sqlx::test]
    async fn a_wrong_method_on_a_party_route_answers_405_with_the_error_body(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let router = build(pool, &config(Environment::Production), openapi::spec());

        let response = router
            .oneshot(Request::delete("/users").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert!(response.headers().contains_key("x-request-id"));
        assert_eq!(body_of(response).await, method_not_allowed_body());
    }

    #[sqlx::test]
    async fn a_malformed_sign_up_body_answers_400_with_the_error_body(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let router = build(pool, &config(Environment::Production), openapi::spec());

        let response = router
            .oneshot(
                Request::post("/users")
                    .header("content-type", "application/json")
                    .body(Body::from("{\"name\":"))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await["error"]["code"], "bad_request");
    }

    #[test]
    fn the_permission_catalog_is_the_one_party_exports() {
        let catalog = permission_catalog();

        assert_eq!(catalog.len(), party::PERMISSIONS.len());
        assert!(catalog.contains(&"member:create"));
    }
}
