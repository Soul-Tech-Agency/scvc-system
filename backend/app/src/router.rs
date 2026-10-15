use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use shared_kernel::http::{ErrorBody, error_response};
use shared_kernel::{Caller, RepositoryError, UseCaseError};
use sqlx::PgPool;
use utoipa::ToSchema;
use utoipa_scalar::{Scalar, Servable};

use crate::adapters::{
    PartyAuthActorDirectory, PartyCompanyDirectory, PartyMembershipDirectory,
    PartyPartnerDirectory, PartyUserDirectory,
};
use crate::config::{Config, Environment};
use crate::middleware;
use crate::middleware::company_kind;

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
    operation_id = "app_health_get",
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

#[derive(Serialize, ToSchema)]
pub struct PermissionsBody {
    #[schema(example = json!(["partner:read", "integration_key:create"]))]
    data: Vec<String>,
}

#[utoipa::path(
    get,
    path = "/permissions",
    operation_id = "app_permission_list",
    tag = "app",
    security(("session" = [])),
    responses(
        (status = 200, description = "The permission catalog: every permission of every module, which members and integration keys can be given", body = PermissionsBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn permissions(
    State(catalog): State<Arc<[&'static str]>>,
    caller: Caller,
) -> Result<Json<PermissionsBody>, UseCaseError> {
    caller.require_user()?;
    Ok(Json(PermissionsBody {
        data: catalog
            .iter()
            .map(|permission| permission.to_string())
            .collect(),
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
    party::PERMISSIONS
        .iter()
        .chain(auth::PERMISSIONS)
        .chain(notification::PERMISSIONS)
        .chain(audit::PERMISSIONS)
        .chain(inventory::PERMISSIONS)
        .copied()
        .collect()
}

fn api_routes(pool: PgPool, config: &Config) -> Router {
    let catalog = permission_catalog();
    let users = Arc::new(PartyUserDirectory::new(pool.clone()));
    let actors = Arc::new(PartyAuthActorDirectory::new(pool.clone()));

    Router::new()
        .route("/permissions", get(permissions))
        .with_state(catalog.clone())
        .merge(company_kind::serving(
            party::router(pool.clone(), catalog.clone()),
            party::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            auth::router(pool.clone(), catalog, config.auth.clone(), users),
            auth::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            audit::router(pool.clone(), actors),
            audit::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            inventory::router(
                pool.clone(),
                Arc::new(PartyPartnerDirectory::new(pool.clone())),
                Arc::new(PartyMembershipDirectory::new(pool.clone())),
                Arc::new(PartyCompanyDirectory::new(pool)),
            ),
            inventory::COMPANY_KINDS,
        ))
}

fn api(routes: Router, config: &Config, pool: &PgPool) -> Router {
    middleware::apply(
        routes
            .fallback(not_found)
            .method_not_allowed_fallback(method_not_allowed),
        config,
        pool,
    )
}

pub fn build(pool: PgPool, config: &Config, spec: utoipa::openapi::OpenApi) -> Router {
    let api = api(api_routes(pool.clone(), config), config, &pool);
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
            auth: auth::Settings {
                code_secret: auth::CodeSecret::new(&[7; 32]).unwrap(),
                log_codes: false,
            },
            notification: notification::Settings {
                app_name: "Safra".to_string(),
            },
            messaging: crate::config::Messaging::Log,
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
    async fn asking_for_a_contact_change_shares_the_rate_limit_budget_of_the_auth_routes(
        pool: PgPool,
    ) {
        let router = build(pool, &config(Environment::Production), openapi::spec());
        let request = |path: &str| {
            Request::post(path)
                .header("x-forwarded-for", "203.0.113.8")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "email": "nova@example.com" }).to_string(),
                ))
                .unwrap()
        };
        for index in 0..20 {
            let path = if index % 2 == 0 {
                "/me/contact-changes"
            } else {
                "/auth/login"
            };
            let response = router.clone().oneshot(request(path)).await.unwrap();
            assert_ne!(response.status(), StatusCode::TOO_MANY_REQUESTS, "{path}");
        }

        let response = router
            .oneshot(request("/me/contact-changes"))
            .await
            .unwrap();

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

    #[sqlx::test]
    async fn a_wrong_method_on_an_api_route_answers_405_with_the_error_body(pool: PgPool) {
        let router = api(
            Router::new().route("/things", get(|| async { "ok" })),
            &config(Environment::Production),
            &pool,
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
        assert_eq!(
            events,
            ["ActionPerformed", "RequestHandled", "UserRegistered"]
        );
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
    fn the_permission_catalog_holds_every_modules_permissions() {
        let catalog = permission_catalog();

        assert_eq!(
            catalog.len(),
            party::PERMISSIONS.len()
                + auth::PERMISSIONS.len()
                + notification::PERMISSIONS.len()
                + audit::PERMISSIONS.len()
                + inventory::PERMISSIONS.len()
        );
        assert!(catalog.contains(&"member:create"));
        assert!(catalog.contains(&"integration_key:create"));
        assert!(catalog.contains(&"change_record:read"));
        assert!(catalog.contains(&"request_record:read"));
        assert!(catalog.contains(&"stock_balance:read"));
    }

    #[test]
    fn the_permission_catalog_has_no_duplicates_and_only_valid_permissions() {
        let catalog = permission_catalog();

        let unique: std::collections::BTreeSet<&str> = catalog.iter().copied().collect();
        assert_eq!(unique.len(), catalog.len());
        for permission in catalog.iter() {
            assert!(
                shared_kernel::value_objects::Permission::new(permission, &catalog).is_ok(),
                "{permission}"
            );
        }
    }

    #[derive(Default)]
    struct SentMessages(std::sync::Mutex<Vec<notification::Message>>);

    #[async_trait::async_trait]
    impl notification::MessageGateway for SentMessages {
        async fn send(
            &self,
            message: &notification::Message,
        ) -> Result<Option<String>, UseCaseError> {
            self.0.lock().unwrap().push(message.clone());
            Ok(None)
        }
    }

    struct Running {
        router: Router,
        pool: PgPool,
        dispatcher: crate::dispatcher::Dispatcher,
        messages: Arc<SentMessages>,
    }

    impl Running {
        async fn start(pool: PgPool) -> Self {
            party::migrate(&pool).await.unwrap();
            auth::migrate(&pool).await.unwrap();
            notification::migrate(&pool).await.unwrap();
            audit::migrate(&pool).await.unwrap();
            inventory::migrate(&pool).await.unwrap();
            let config = config(Environment::Production);
            let messages = Arc::new(SentMessages::default());
            let dispatcher = crate::dispatcher::Dispatcher::new(
                pool.clone(),
                crate::subscribers(&pool, &config, messages.clone()),
            );
            Self {
                router: build(pool.clone(), &config, openapi::spec()),
                pool,
                dispatcher,
                messages,
            }
        }

        async fn sent_code(&self) -> String {
            self.dispatcher.deliver_pending().await;
            self.messages
                .0
                .lock()
                .unwrap()
                .iter()
                .rev()
                .flat_map(|message| message.body.split_whitespace())
                .find(|word| word.len() == 6 && word.bytes().all(|byte| byte.is_ascii_digit()))
                .unwrap()
                .to_string()
        }

        async fn sent_with(&self, template: &str) -> Vec<notification::Message> {
            self.dispatcher.deliver_pending().await;
            self.messages
                .0
                .lock()
                .unwrap()
                .iter()
                .filter(|message| message.template.to_string() == template)
                .cloned()
                .collect()
        }

        async fn call(
            &self,
            method: &str,
            path: &str,
            credential: Option<&str>,
            company: Option<&str>,
            body: Option<Value>,
        ) -> (StatusCode, axum::http::HeaderMap, Value) {
            let mut builder = Request::builder()
                .method(method)
                .uri(path)
                .header("origin", "https://app.example.com")
                .header("content-type", "application/json");
            if let Some(credential) = credential {
                builder = if credential.starts_with("Bearer ") {
                    builder.header("authorization", credential)
                } else {
                    builder.header("cookie", format!("session={credential}"))
                };
            }
            if let Some(company) = company {
                builder = builder.header("x-company-id", company);
            }
            let request = builder
                .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
                .unwrap();
            let response = self.router.clone().oneshot(request).await.unwrap();
            let status = response.status();
            let headers = response.headers().clone();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (
                status,
                headers,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            )
        }

        async fn after_delivery<T>(&self, query: &str) -> T
        where
            T: for<'r> sqlx::Decode<'r, sqlx::Postgres> + sqlx::Type<sqlx::Postgres> + Send + Unpin,
        {
            self.dispatcher.deliver_pending().await;
            sqlx::query_scalar(sqlx::AssertSqlSafe(query.to_string()))
                .fetch_one(&self.pool)
                .await
                .unwrap()
        }

        async fn sign_up_and_log_in(&self) -> String {
            let (status, _, _) = self
                .call(
                    "POST",
                    "/users",
                    None,
                    None,
                    Some(json!({
                        "name": "Dora",
                        "email": "dora@example.com",
                        "phone": "(14) 95555-5555",
                        "document": "390.533.447-05",
                        "confirmation_channel": "email"
                    })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED);
            let code = self.sent_code().await;
            let template: String = self
                .after_delivery("SELECT template FROM notification.deliveries")
                .await;
            assert_eq!(template, "sign_up_code");

            let (status, headers, body) = self
                .call(
                    "POST",
                    "/auth/sessions",
                    None,
                    None,
                    Some(json!({ "contact": "dora@example.com", "code": code })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
            let _: Uuid = self
                .after_delivery("SELECT id FROM party.users WHERE confirmed_at IS NOT NULL")
                .await;
            headers["set-cookie"]
                .to_str()
                .unwrap()
                .trim_start_matches("session=")
                .split(';')
                .next()
                .unwrap()
                .to_string()
        }

        async fn company_of(&self, token: &str) -> String {
            let (status, _, body) = self
                .call(
                    "POST",
                    "/companies",
                    Some(token),
                    None,
                    Some(json!({
                        "name": "Cerealista Boa Safra",
                        "document": "11.222.333/0001-81",
                        "kind": "grain_merchant"
                    })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
            body["data"]["id"].as_str().unwrap().to_string()
        }
    }

    use uuid::Uuid;

    #[sqlx::test]
    async fn the_main_flow_works_end_to_end_with_a_real_session(pool: PgPool) {
        let api = Running::start(pool).await;

        let token = api.sign_up_and_log_in().await;

        let (status, _, me) = api.call("GET", "/me", Some(&token), None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(me["data"]["email"], "dora@example.com");
        assert!(me["data"]["confirmed_at"].is_string());

        let company = api.company_of(&token).await;
        let (status, _, companies) = api
            .call("GET", "/companies", Some(&token), None, None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(companies["meta"]["total"], 1);
        assert_eq!(companies["data"][0]["membership"]["role"], "owner");

        let (status, _, partner) = api
            .call(
                "POST",
                "/partners",
                Some(&token),
                Some(&company),
                Some(json!({
                    "name": "João da Silva",
                    "phone": "(14) 98888-7777",
                    "document": "529.982.247-25",
                    "types": ["producer"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{partner}");
        let (status, _, partners) = api
            .call(
                "GET",
                "/partners?search=joao",
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(partners["meta"]["total"], 1);

        let (status, _, sessions) = api
            .call("GET", "/auth/sessions", Some(&token), None, None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(sessions["data"][0]["current"], true);

        let (status, headers, _) = api
            .call("DELETE", "/auth/sessions/current", Some(&token), None, None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            headers["set-cookie"]
                .to_str()
                .unwrap()
                .contains("Max-Age=0")
        );
        let (status, _, _) = api.call("GET", "/me", Some(&token), None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let records: Vec<Value> = sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events
             WHERE event_type = 'RequestHandled' AND payload->'payload'->>'route' = '/partners'
             ORDER BY created_at, id",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["company_id"], company.as_str());
        assert_eq!(records[1]["params"]["query"]["search"], "[anonymized]");
    }

    #[sqlx::test]
    async fn a_sign_up_and_a_partner_registration_end_up_in_the_audit(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let (status, _, partner) = api
            .call(
                "POST",
                "/partners",
                Some(&token),
                Some(&company),
                Some(json!({
                    "name": "João da Silva",
                    "phone": "(14) 98888-7777",
                    "document": "529.982.247-25",
                    "types": ["producer"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{partner}");
        api.dispatcher.deliver_pending().await;

        let (status, _, changes) = api
            .call(
                "GET",
                "/change-records?entity=partner",
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        let (_, _, requests) = api
            .call(
                "GET",
                "/request-records?route=/partners&method=post",
                Some(&token),
                Some(&company),
                None,
            )
            .await;

        assert_eq!(status, StatusCode::OK, "{changes}");
        assert_eq!(changes["meta"]["total"], 1);
        let change = &changes["data"][0];
        assert_eq!(change["action"], "party.partner.register");
        assert_eq!(change["entity_id"], partner["data"]["id"]);
        assert_eq!(change["actor_kind"], "user");
        assert_eq!(change["actor_name"], "Dora");
        assert_eq!(change["after"]["name"], "João da Silva");
        assert_eq!(requests["meta"]["total"], 1, "{requests}");
        assert_eq!(requests["data"][0]["status"], 201);
        assert_eq!(requests["data"][0]["actor_name"], "Dora");
        assert_eq!(requests["data"][0]["request_id"], change["request_id"]);
        let sign_up: (i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM audit.change_records
                WHERE action = 'party.user.register' AND company_id IS NULL),
               (SELECT count(*) FROM audit.request_records
                WHERE route = '/users' AND method = 'POST' AND company_id IS NULL)",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(sign_up, (1, 1));
    }

    async fn confirmed_user_ana(api: &Running) -> Uuid {
        let (status, _, body) = api
            .call(
                "POST",
                "/users",
                None,
                None,
                Some(json!({
                    "name": "Ana",
                    "email": "ana@example.com",
                    "phone": "(14) 99999-9999",
                    "document": "529.982.247-25",
                    "confirmation_channel": "email"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        sqlx::query_scalar(
            "UPDATE party.users SET confirmed_at = now() WHERE email = 'ana@example.com' RETURNING id",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap()
    }

    async fn add_ana(api: &Running, token: &str, company: &str) -> String {
        let (status, _, body) = api
            .call(
                "POST",
                "/members",
                Some(token),
                Some(company),
                Some(json!({
                    "contact": "ana@example.com",
                    "role": "restricted",
                    "permissions": ["partner:read"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["data"]["id"].as_str().unwrap().to_string()
    }

    #[sqlx::test]
    async fn ac7_and_ac9_an_added_member_is_told_by_email_and_whatsapp_and_each_message_is_a_delivery(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let ana = confirmed_user_ana(&api).await;

        add_ana(&api, &token, &company).await;

        let sent = api.sent_with("member_added").await;
        assert_eq!(sent.len(), 2);
        let body = "Você foi adicionado à companhia Cerealista Boa Safra no Safra. Para acessar, entre com o seu e-mail ou telefone.";
        let email = &sent[0];
        assert_eq!(email.channel.as_str(), "email");
        assert_eq!(email.destination, "ana@example.com");
        assert_eq!(
            email.subject.as_deref(),
            Some("Você foi adicionado à companhia Cerealista Boa Safra")
        );
        assert_eq!(email.body, body);
        let whatsapp = &sent[1];
        assert_eq!(whatsapp.channel.as_str(), "whatsapp");
        assert_eq!(whatsapp.destination, "+5514999999999");
        assert_eq!(whatsapp.subject, None);
        assert_eq!(whatsapp.body, body);

        let deliveries: Vec<(String, String, Uuid)> = sqlx::query_as(
            "SELECT channel, destination, user_id FROM notification.deliveries
             WHERE template = 'member_added' ORDER BY channel",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap();
        assert_eq!(
            deliveries,
            [
                ("email".to_string(), "ana@example.com".to_string(), ana),
                ("whatsapp".to_string(), "+5514999999999".to_string(), ana),
            ]
        );
        let audits: Vec<Value> = sqlx::query_scalar(
            "SELECT jsonb_build_object(
                      'action', action, 'entity', entity, 'company_id', company_id,
                      'actor_kind', actor_kind, 'after', after,
                      'personal_fields', to_jsonb(personal_fields),
                      'subject_ids', to_jsonb(subject_ids))
             FROM audit.change_records
             WHERE action IN ('party.member.register', 'notification.delivery.register')
               AND after->>'template' IS DISTINCT FROM 'sign_up_code'
             ORDER BY occurred_at, id",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap();
        let registered: Vec<&Value> = audits
            .iter()
            .filter(|audit| audit["action"] == "party.member.register")
            .collect();
        assert_eq!(registered.len(), 1);
        assert_eq!(registered[0]["subject_ids"], json!([ana]));
        let delivered: Vec<&Value> = audits
            .iter()
            .filter(|audit| {
                audit["action"] == "notification.delivery.register"
                    && audit["after"]["template"] == "member_added"
            })
            .collect();
        assert_eq!(delivered.len(), 2);
        for audit in delivered {
            assert_eq!(audit["entity"], "delivery");
            assert_eq!(audit["subject_ids"], json!([ana]));
            assert_eq!(audit["personal_fields"], json!(["/destination"]));
            assert_eq!(audit["company_id"], company.as_str());
            assert_eq!(audit["actor_kind"], "system");
            assert!(!audit.to_string().contains("Você foi adicionado"));
        }
        let pending: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'MemberAdded'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(pending, 0);
    }

    #[sqlx::test]
    async fn ac8_a_member_removed_before_the_message_went_out_is_told_nothing(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        confirmed_user_ana(&api).await;
        let member_id = add_ana(&api, &token, &company).await;
        let (status, _, body) = api
            .call(
                "DELETE",
                &format!("/members/{member_id}"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");

        let sent = api.sent_with("member_added").await;

        assert!(sent.is_empty());
        let deliveries: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM notification.deliveries WHERE template = 'member_added'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(deliveries, 0);
        let handled: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM notification.inbox WHERE subscriber = 'notification.MemberAdded'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(handled, 1);
        let pending: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'MemberAdded'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(pending, 0);
    }

    #[sqlx::test]
    async fn a_sign_up_code_is_a_delivery_that_never_stores_the_code(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        assert!(!token.is_empty());

        let stored: Vec<String> = sqlx::query_scalar(
            "SELECT row_to_json(d)::text FROM notification.deliveries d
             UNION ALL SELECT payload::text FROM outbox.events
             UNION ALL SELECT row_to_json(i)::text FROM notification.inbox i",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap();

        assert!(!stored.is_empty());
        let code = api
            .messages
            .0
            .lock()
            .unwrap()
            .iter()
            .flat_map(|message| message.body.split_whitespace())
            .find(|word| word.len() == 6 && word.bytes().all(|byte| byte.is_ascii_digit()))
            .unwrap()
            .to_string();
        for text in stored {
            assert!(!text.contains(&code), "{text}");
        }
    }

    #[sqlx::test]
    async fn the_route_template_and_its_parameters_are_recorded(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let missing = Uuid::now_v7();

        let (status, _, _) = api
            .call(
                "GET",
                &format!("/partners/{missing}"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        let record: Value = api
            .after_delivery(
                "SELECT jsonb_build_object('params', params, 'status', status)
                 FROM audit.request_records WHERE route = '/partners/{id}'",
            )
            .await;
        assert_eq!(record["params"]["path"]["id"], missing.to_string());
        assert_eq!(record["status"], 404);
    }

    #[sqlx::test]
    async fn a_request_the_middleware_rejects_is_recorded_with_its_route_template(pool: PgPool) {
        let api = Running::start(pool).await;
        let id = Uuid::now_v7();

        let (status, _, _) = api
            .call(
                "GET",
                &format!("/partners/{id}"),
                Some("unknown"),
                None,
                None,
            )
            .await;

        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let record: Value = api
            .after_delivery(
                "SELECT jsonb_build_object(
                          'route', route, 'params', params,
                          'actor_kind', actor_kind, 'actor_id', actor_id)
                 FROM audit.request_records WHERE status = 401",
            )
            .await;
        assert_eq!(record["route"], "/partners/{id}");
        assert_eq!(record["params"]["path"]["id"], id.to_string());
        assert_eq!(record["actor_kind"], "anonymous");
        assert_eq!(record["actor_id"], Value::Null);
    }

    #[sqlx::test]
    async fn a_user_who_is_not_a_member_of_the_header_company_gets_403(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;

        let (status, _, body) = api
            .call(
                "GET",
                "/partners",
                Some(&token),
                Some(&Uuid::now_v7().to_string()),
                None,
            )
            .await;

        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "forbidden");
    }

    #[sqlx::test]
    async fn a_stale_company_header_never_locks_the_user_out_of_routes_without_a_company(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let stale = Uuid::now_v7().to_string();

        for header in [stale.as_str(), "not-a-uuid"] {
            for path in ["/me", "/companies", "/permissions", "/auth/sessions"] {
                let (status, _, _) = api
                    .call("GET", path, Some(&token), Some(header), None)
                    .await;
                assert_eq!(status, StatusCode::OK, "{path} {header}");
            }
        }
        let (status, _, body) = api
            .call("GET", "/partners", Some(&token), Some("not-a-uuid"), None)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "bad_request");
    }

    #[sqlx::test]
    async fn an_integration_key_works_with_its_permissions_until_its_company_is_removed(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let (status, _, created) = api
            .call(
                "POST",
                "/integration-keys",
                Some(&token),
                Some(&company),
                Some(json!({ "name": "Automação da balança", "permissions": ["partner:read"] })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let key = format!("Bearer {}", created["key"].as_str().unwrap());

        let (allowed, _, _) = api.call("GET", "/partners", Some(&key), None, None).await;
        let (denied, _, _) = api.call("GET", "/members", Some(&key), None, None).await;
        let (keys, _, _) = api
            .call("GET", "/integration-keys", Some(&key), None, None)
            .await;
        assert_eq!(allowed, StatusCode::OK);
        assert_eq!(denied, StatusCode::FORBIDDEN);
        assert_eq!(keys, StatusCode::FORBIDDEN);

        let (status, _, _) = api
            .call("DELETE", "/company", Some(&token), Some(&company), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        let _: Uuid = api
            .after_delivery("SELECT id FROM auth.integration_keys WHERE revoked_at IS NOT NULL")
            .await;
        let (status, _, _) = api.call("GET", "/partners", Some(&key), None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[sqlx::test]
    async fn the_permission_catalog_is_served_to_logged_in_users(pool: PgPool) {
        let api = Running::start(pool).await;
        let (anonymous, _, _) = api.call("GET", "/permissions", None, None, None).await;
        let token = api.sign_up_and_log_in().await;

        let (status, _, body) = api
            .call("GET", "/permissions", Some(&token), None, None)
            .await;

        assert_eq!(anonymous, StatusCode::UNAUTHORIZED);
        assert_eq!(status, StatusCode::OK);
        let catalog: Vec<String> = serde_json::from_value(body["data"].clone()).unwrap();
        assert_eq!(
            catalog,
            permission_catalog()
                .iter()
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
        );
    }

    #[sqlx::test]
    async fn an_integration_key_cannot_read_the_permission_catalog(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let (_, _, created) = api
            .call(
                "POST",
                "/integration-keys",
                Some(&token),
                Some(&company),
                Some(json!({ "name": "Automação da balança", "permissions": ["partner:read"] })),
            )
            .await;
        let key = format!("Bearer {}", created["key"].as_str().unwrap());

        let (status, _, body) = api
            .call("GET", "/permissions", Some(&key), None, None)
            .await;

        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "forbidden");
    }

    #[sqlx::test]
    async fn a_stale_cookie_stops_the_login_once_and_is_cleared_so_the_next_try_works(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let body = || Some(json!({ "contact": "ninguem@example.com" }));

        let (stale, headers, error) = api
            .call(
                "POST",
                "/auth/codes",
                Some("expired-or-unknown"),
                None,
                body(),
            )
            .await;
        let (retry, _, accepted) = api.call("POST", "/auth/codes", None, None, body()).await;

        assert_eq!(stale, StatusCode::UNAUTHORIZED);
        assert_eq!(error["error"]["code"], "unauthenticated");
        let cleared = headers["set-cookie"].to_str().unwrap();
        assert!(cleared.starts_with("session=;"));
        assert!(cleared.contains("Max-Age=0"));
        assert_eq!(retry, StatusCode::ACCEPTED);
        assert_eq!(accepted, json!({ "data": { "status": "accepted" } }));
    }

    #[sqlx::test]
    async fn both_ways_of_clearing_the_cookie_send_exactly_the_same_cookie(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;

        let (status, by_logout, _) = api
            .call("DELETE", "/auth/sessions/current", Some(&token), None, None)
            .await;
        let (stale, by_middleware, _) = api.call("GET", "/me", Some(&token), None, None).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(stale, StatusCode::UNAUTHORIZED);
        assert_eq!(by_logout["set-cookie"], by_middleware["set-cookie"]);
        assert_eq!(
            by_logout["set-cookie"],
            "session=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0"
        );
    }

    #[sqlx::test]
    async fn the_session_routes_that_change_data_need_an_allowed_origin_with_the_cookie(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let attempt = |method: &'static str, uri: &'static str, origin: Option<&'static str>| {
            let mut builder = Request::builder()
                .method(method)
                .uri(uri)
                .header("cookie", format!("session={token}"));
            if let Some(origin) = origin {
                builder = builder.header("origin", origin);
            }
            builder.body(Body::empty()).unwrap()
        };

        for (method, uri) in [
            ("DELETE", "/auth/sessions"),
            ("DELETE", "/auth/sessions/current"),
        ] {
            for origin in [None, Some("https://evil.example.com")] {
                let response = api
                    .router
                    .clone()
                    .oneshot(attempt(method, uri, origin))
                    .await
                    .unwrap();

                assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {uri}");
            }
            let (status, _, _) = api.call("GET", "/me", Some(&token), None, None).await;
            assert_eq!(status, StatusCode::OK, "{method} {uri}");
        }

        let response = api
            .router
            .clone()
            .oneshot(attempt(
                "DELETE",
                "/auth/sessions",
                Some("https://app.example.com"),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            response.headers()["set-cookie"]
                .to_str()
                .unwrap()
                .contains("Max-Age=0")
        );
        let (status, _, _) = api.call("GET", "/me", Some(&token), None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    fn session_cookie(headers: &axum::http::HeaderMap) -> String {
        headers["set-cookie"]
            .to_str()
            .unwrap()
            .trim_start_matches("session=")
            .split(';')
            .next()
            .unwrap()
            .to_string()
    }

    async fn register_joao(api: &Running, token: &str, company: &str) -> String {
        let (status, _, partner) = api
            .call(
                "POST",
                "/partners",
                Some(token),
                Some(company),
                Some(json!({
                    "name": "João da Silva",
                    "phone": "(14) 98888-7777",
                    "document": "529.982.247-25",
                    "types": ["producer"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{partner}");
        partner["data"]["id"].as_str().unwrap().to_string()
    }

    #[sqlx::test]
    async fn a_company_never_sees_the_audit_records_of_another_company(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company_a = api.company_of(&token).await;
        let (status, _, second) = api
            .call(
                "POST",
                "/companies",
                Some(&token),
                None,
                Some(json!({
                    "name": "Fazenda Santa Rita",
                    "document": "11.444.777/0001-61",
                    "kind": "farm"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{second}");
        let company_b = second["data"]["id"].as_str().unwrap().to_string();
        register_joao(&api, &token, &company_a).await;
        api.dispatcher.deliver_pending().await;
        let (_, _, in_a) = api
            .call(
                "GET",
                "/change-records?entity=partner",
                Some(&token),
                Some(&company_a),
                None,
            )
            .await;
        let change_of_a = in_a["data"][0]["id"].as_str().unwrap().to_string();
        let (_, _, requests_of_a) = api
            .call(
                "GET",
                "/request-records?route=/partners",
                Some(&token),
                Some(&company_a),
                None,
            )
            .await;
        let request_of_a = requests_of_a["data"][0]["id"].as_str().unwrap().to_string();
        assert_eq!(in_a["meta"]["total"], 1);
        assert_eq!(requests_of_a["meta"]["total"], 1);

        let (status, _, changes_in_b) = api
            .call(
                "GET",
                "/change-records?entity=partner",
                Some(&token),
                Some(&company_b),
                None,
            )
            .await;
        let (_, _, requests_in_b) = api
            .call(
                "GET",
                "/request-records?route=/partners",
                Some(&token),
                Some(&company_b),
                None,
            )
            .await;
        let (change_status, _, change_error) = api
            .call(
                "GET",
                &format!("/change-records/{change_of_a}"),
                Some(&token),
                Some(&company_b),
                None,
            )
            .await;
        let (request_status, _, request_error) = api
            .call(
                "GET",
                &format!("/request-records/{request_of_a}"),
                Some(&token),
                Some(&company_b),
                None,
            )
            .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(changes_in_b["meta"]["total"], 0, "{changes_in_b}");
        assert_eq!(requests_in_b["meta"]["total"], 0, "{requests_in_b}");
        assert_eq!(change_status, StatusCode::NOT_FOUND);
        assert_eq!(change_error["error"]["code"], "not_found");
        assert_eq!(request_status, StatusCode::NOT_FOUND);
        assert_eq!(request_error["error"]["code"], "not_found");
    }

    #[sqlx::test]
    async fn the_audit_reads_need_their_own_permissions_and_are_audited(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        register_joao(&api, &token, &company).await;
        let mut keys = Vec::new();
        for (name, permission) in [
            ("Leitor de alterações", "change_record:read"),
            ("Leitor de requisições", "request_record:read"),
            ("Leitor de parceiros", "partner:read"),
        ] {
            let (status, _, created) = api
                .call(
                    "POST",
                    "/integration-keys",
                    Some(&token),
                    Some(&company),
                    Some(json!({ "name": name, "permissions": [permission] })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{created}");
            keys.push(format!("Bearer {}", created["key"].as_str().unwrap()));
        }
        let (changes_key, requests_key, other_key) = (&keys[0], &keys[1], &keys[2]);
        api.dispatcher.deliver_pending().await;

        let (changes, _, changes_body) = api
            .call("GET", "/change-records", Some(changes_key), None, None)
            .await;
        let (changes_by_request_key, _, _) = api
            .call("GET", "/change-records", Some(requests_key), None, None)
            .await;
        let (requests_by_change_key, _, _) = api
            .call("GET", "/request-records", Some(changes_key), None, None)
            .await;
        let (changes_by_other_key, _, _) = api
            .call("GET", "/change-records", Some(other_key), None, None)
            .await;
        let (requests_by_other_key, _, _) = api
            .call("GET", "/request-records", Some(other_key), None, None)
            .await;
        let change_id = changes_body["data"][0]["id"].as_str().unwrap().to_string();
        let (one_by_request_key, _, _) = api
            .call(
                "GET",
                &format!("/change-records/{change_id}"),
                Some(requests_key),
                None,
                None,
            )
            .await;
        let (one_by_change_key, _, _) = api
            .call(
                "GET",
                &format!("/change-records/{change_id}"),
                Some(changes_key),
                None,
                None,
            )
            .await;
        api.dispatcher.deliver_pending().await;
        let (requests, _, requests_body) = api
            .call(
                "GET",
                "/request-records?route=/change-records&method=get",
                Some(requests_key),
                None,
                None,
            )
            .await;

        assert_eq!(changes, StatusCode::OK, "{changes_body}");
        assert_eq!(changes_by_request_key, StatusCode::FORBIDDEN);
        assert_eq!(requests_by_change_key, StatusCode::FORBIDDEN);
        assert_eq!(changes_by_other_key, StatusCode::FORBIDDEN);
        assert_eq!(requests_by_other_key, StatusCode::FORBIDDEN);
        assert_eq!(one_by_request_key, StatusCode::FORBIDDEN);
        assert_eq!(one_by_change_key, StatusCode::OK);
        assert_eq!(requests, StatusCode::OK, "{requests_body}");
        let reads: Vec<&Value> = requests_body["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|record| record["actor_kind"] == "integration")
            .collect();
        assert!(reads.len() >= 3, "{requests_body}");
        assert!(reads.iter().any(
            |record| record["actor_name"] == "Leitor de alterações" && record["status"] == 200
        ));
        assert!(reads.iter().any(
            |record| record["actor_name"] == "Leitor de requisições" && record["status"] == 403
        ));
    }

    #[sqlx::test]
    async fn a_purged_partner_is_anonymized_in_the_audit_through_the_whole_flow(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let partner_id = register_joao(&api, &token, &company).await;
        let (status, _, updated) = api
            .call(
                "PATCH",
                &format!("/partners/{partner_id}"),
                Some(&token),
                Some(&company),
                Some(json!({ "name": "João Silva Júnior" })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{updated}");
        api.dispatcher.deliver_pending().await;
        let uri = format!("/change-records?entity=partner&entity_id={partner_id}");
        let (_, _, before_the_purge) = api
            .call("GET", &uri, Some(&token), Some(&company), None)
            .await;
        assert_eq!(before_the_purge["meta"]["total"], 2, "{before_the_purge}");
        assert!(before_the_purge.to_string().contains("João Silva Júnior"));

        let (status, _, purged) = api
            .call(
                "POST",
                &format!("/partners/{partner_id}/purge"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{purged}");
        api.dispatcher.deliver_pending().await;

        let (_, _, after_the_purge) = api
            .call("GET", &uri, Some(&token), Some(&company), None)
            .await;
        assert_eq!(after_the_purge["meta"]["total"], 3, "{after_the_purge}");
        let text = after_the_purge.to_string();
        for personal in ["João", "Silva", "98888", "529.982", "52998224725"] {
            assert!(!text.contains(personal), "{personal}: {text}");
        }
        for record in after_the_purge["data"].as_array().unwrap() {
            assert!(record["anonymized_at"].is_string(), "{record}");
            assert_eq!(record["actor_name"], "Dora");
        }
        let (still_there, in_plain_text): (i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM audit.change_records
                WHERE subject_ids @> ARRAY[$1]::uuid[]),
               (SELECT count(*) FROM audit.change_records
                WHERE before::text ~ 'Silva|98888|52998224725'
                   OR after::text ~ 'Silva|98888|52998224725')",
        )
        .bind(partner_id.parse::<Uuid>().unwrap())
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!((still_there, in_plain_text), (0, 0));
        let (_, _, anonymizations) = api
            .call(
                "GET",
                "/change-records?action=audit.records.anonymize",
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(anonymizations["meta"]["total"], 1, "{anonymizations}");
        assert_eq!(anonymizations["data"][0]["actor_kind"], "system");
        assert_eq!(anonymizations["data"][0]["entity"], "partner");
        let counts = &anonymizations["data"][0]["after"];
        assert_eq!(counts["request_records"], 0);
        assert!(
            [2, 3].contains(&counts["change_records"].as_i64().unwrap()),
            "{counts}"
        );
        assert_eq!(counts.as_object().unwrap().len(), 2);
        assert!(!anonymizations.to_string().contains(&partner_id));
    }

    #[sqlx::test]
    async fn a_purged_user_is_replaced_in_the_audit_through_the_whole_flow(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let ana = confirmed_user_ana(&api).await;
        add_ana(&api, &token, &company).await;
        let (status, _, _) = api
            .call(
                "POST",
                "/auth/codes",
                None,
                None,
                Some(json!({ "contact": "ana@example.com" })),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let code = api.sent_code().await;
        let (status, headers, body) = api
            .call(
                "POST",
                "/auth/sessions",
                None,
                None,
                Some(json!({ "contact": "ana@example.com", "code": code })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let ana_token = session_cookie(&headers);
        let (status, _, _) = api
            .call("GET", "/partners", Some(&ana_token), Some(&company), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        api.dispatcher.deliver_pending().await;
        sqlx::query(
            "UPDATE audit.request_records
             SET ip = '203.0.113.9', user_agent = 'Mozilla/5.0' WHERE actor_id = $1",
        )
        .bind(ana)
        .execute(&api.pool)
        .await
        .unwrap();
        let (_, _, by_ana) = api
            .call(
                "GET",
                &format!("/request-records?actor_id={ana}"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert!(by_ana["meta"]["total"].as_i64().unwrap() >= 1, "{by_ana}");
        assert_eq!(by_ana["data"][0]["actor_name"], "Ana");

        let before_the_purge: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit.change_records
             WHERE before::text ~ 'ana@example.com|99999-9999|5514999999999|52998224725|529\\.982|\"Ana\"'
                OR after::text ~ 'ana@example.com|99999-9999|5514999999999|52998224725|529\\.982|\"Ana\"'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert!(before_the_purge >= 2, "{before_the_purge}");

        let (status, _, purged) = api
            .call("POST", "/me/purge", Some(&ana_token), None, None)
            .await;
        assert_eq!(status, StatusCode::OK, "{purged}");
        api.dispatcher.deliver_pending().await;

        let (_, _, after_the_purge) = api
            .call(
                "GET",
                &format!("/request-records?actor_id={ana}"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(after_the_purge["meta"]["total"], 0, "{after_the_purge}");
        let (as_actor_or_subject, with_ip, with_personal_data): (i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM audit.request_records WHERE actor_id = $1)
                 + (SELECT count(*) FROM audit.change_records
                    WHERE actor_id = $1 OR subject_ids @> ARRAY[$1]::uuid[]),
               (SELECT count(*) FROM audit.request_records
                WHERE anonymized_at IS NOT NULL AND (ip IS NOT NULL OR user_agent IS NOT NULL)),
               (SELECT count(*) FROM audit.change_records
                WHERE before::text ~ 'ana@example.com|99999-9999|5514999999999|52998224725|529\\.982|\"Ana\"'
                   OR after::text ~ 'ana@example.com|99999-9999|5514999999999|52998224725|529\\.982|\"Ana\"')",
        )
        .bind(ana)
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(
            (as_actor_or_subject, with_ip, with_personal_data),
            (0, 0, 0)
        );
        let replaced: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit.request_records
             WHERE anonymized_at IS NOT NULL AND actor_kind = 'user'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert!(replaced >= 1);
        let (count, company_id, entity_id): (i64, Option<Uuid>, Uuid) = sqlx::query_as(
            "SELECT count(*) OVER (), company_id, entity_id FROM audit.change_records
             WHERE action = 'audit.records.anonymize' AND entity = 'user'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(count, 1);
        assert_eq!(company_id, None);
        assert_ne!(entity_id, ana);
    }

    #[sqlx::test]
    async fn a_company_purged_event_clears_the_states_and_keeps_who_did_what(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        register_joao(&api, &token, &company).await;
        api.dispatcher.deliver_pending().await;
        let company_id: Uuid = company.parse().unwrap();
        let mut connection = api.pool.acquire().await.unwrap();
        shared_kernel::outbox::enqueue_events(
            &mut connection,
            &[shared_kernel::events::EventEnvelope::new(
                &shared_kernel::Caller::system(None),
                &shared_kernel::events::CompanyPurged { company_id },
            )],
        )
        .await
        .unwrap();
        drop(connection);

        api.dispatcher.deliver_pending().await;

        let (status, _, changes) = api
            .call("GET", "/change-records", Some(&token), Some(&company), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{changes}");
        let records = changes["data"].as_array().unwrap();
        assert!(!records.is_empty());
        for record in records {
            if record["action"] == "audit.records.anonymize" {
                continue;
            }
            assert_eq!(record["before"], Value::Null, "{record}");
            assert_eq!(record["after"], Value::Null, "{record}");
            assert!(record["action"].is_string());
            assert!(record["occurred_at"].is_string());
        }
        assert!(
            records
                .iter()
                .any(|record| record["action"] == "party.partner.register"
                    && record["actor_name"] == "Dora")
        );
        let requests_with_ip_or_user: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit.request_records
             WHERE company_id = $1 AND actor_kind = 'user' AND anonymized_at IS NOT NULL",
        )
        .bind(company_id)
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(requests_with_ip_or_user, 0);
    }

    fn code_in(message: &notification::Message) -> String {
        message
            .body
            .split_whitespace()
            .find(|word| word.len() == 6 && word.bytes().all(|byte| byte.is_ascii_digit()))
            .unwrap()
            .to_string()
    }

    async fn log_in_by_phone(api: &Running) -> String {
        let (status, _, _) = api
            .call(
                "POST",
                "/auth/codes",
                None,
                None,
                Some(json!({ "contact": "(14) 95555-5555" })),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let code = code_in(api.sent_with("login_code").await.last().unwrap());
        let (status, headers, body) = api
            .call(
                "POST",
                "/auth/sessions",
                None,
                None,
                Some(json!({ "contact": "(14) 95555-5555", "code": code })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        session_cookie(&headers)
    }

    async fn ask_contact_change(api: &Running, token: &str, body: Value) -> Value {
        let stale_company = Uuid::now_v7().to_string();
        let (status, _, answer) = api
            .call(
                "POST",
                "/me/contact-changes",
                Some(token),
                Some(&stale_company),
                Some(body),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{answer}");
        answer
    }

    async fn confirm_contact_change(
        api: &Running,
        token: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let (status, _, answer) = api
            .call(
                "POST",
                "/auth/contact-changes",
                Some(token),
                None,
                Some(body),
            )
            .await;
        (status, answer)
    }

    async fn email_of_me(api: &Running, token: &str) -> Value {
        api.dispatcher.deliver_pending().await;
        let (status, _, me) = api.call("GET", "/me", Some(token), None, None).await;
        assert_eq!(status, StatusCode::OK, "{me}");
        me["data"]["email"].clone()
    }

    #[sqlx::test]
    async fn ac1_ac5_ac10_an_email_change_takes_effect_only_after_the_code_sent_to_it(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let other_device = log_in_by_phone(&api).await;

        let pending =
            ask_contact_change(&api, &token, json!({ "email": "nova@example.com" })).await;

        assert_eq!(pending["data"]["channel"], "email");
        assert_eq!(pending["data"]["destination"], "nova@example.com");
        assert_eq!(email_of_me(&api, &token).await, "dora@example.com");
        let sent = api.sent_with("contact_change_code").await;
        assert_eq!(sent.len(), 1);
        let code = code_in(&sent[0]);
        assert_eq!(sent[0].channel.as_str(), "email");
        assert_eq!(sent[0].destination, "nova@example.com");
        assert_eq!(
            sent[0].subject.as_deref(),
            Some(format!("Confirme seu novo e-mail: {code}").as_str())
        );

        let (status, confirmed) = confirm_contact_change(
            &api,
            &token,
            json!({ "email": "nova@example.com", "code": code }),
        )
        .await;

        assert_eq!(status, StatusCode::OK, "{confirmed}");
        assert_eq!(email_of_me(&api, &token).await, "nova@example.com");
        let (ended, _, _) = api
            .call("GET", "/me", Some(&other_device), None, None)
            .await;
        assert_eq!(ended, StatusCode::UNAUTHORIZED);
        let pending_changes: i64 = sqlx::query_scalar("SELECT count(*) FROM party.contact_changes")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(pending_changes, 0);

        sqlx::query("UPDATE auth.login_codes SET created_at = created_at - interval '2 minutes'")
            .execute(&api.pool)
            .await
            .unwrap();
        let logins_before = api.sent_with("login_code").await.len();
        for contact in ["nova@example.com", "dora@example.com"] {
            let (status, _, body) = api
                .call(
                    "POST",
                    "/auth/codes",
                    None,
                    None,
                    Some(json!({ "contact": contact })),
                )
                .await;
            assert_eq!(status, StatusCode::ACCEPTED);
            assert_eq!(body, json!({ "data": { "status": "accepted" } }));
        }
        let logins = api.sent_with("login_code").await;
        assert_eq!(logins.len(), logins_before + 1);
        assert_eq!(logins.last().unwrap().destination, "nova@example.com");
    }

    #[sqlx::test]
    async fn ac11_the_request_the_confirmation_and_the_change_are_audited_without_the_code(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        ask_contact_change(&api, &token, json!({ "email": "nova@example.com" })).await;
        let code = code_in(&api.sent_with("contact_change_code").await[0]);
        let (status, _) = confirm_contact_change(
            &api,
            &token,
            json!({ "email": "nova@example.com", "code": code }),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        api.dispatcher.deliver_pending().await;
        api.dispatcher.deliver_pending().await;

        let records: Vec<Value> = sqlx::query_scalar(
            "SELECT jsonb_build_object(
                      'action', action, 'company_id', company_id, 'before', before,
                      'after', after, 'personal_fields', to_jsonb(personal_fields),
                      'subject_ids', to_jsonb(subject_ids))
             FROM audit.change_records
             WHERE action IN ('party.contact_change.register',
                              'auth.login_code.confirm_contact_change',
                              'party.user.change_contact')
             ORDER BY occurred_at, id",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap();
        let actions: Vec<&str> = records
            .iter()
            .map(|record| record["action"].as_str().unwrap())
            .collect();
        assert_eq!(
            actions,
            [
                "party.contact_change.register",
                "auth.login_code.confirm_contact_change",
                "party.user.change_contact",
            ]
        );
        assert_eq!(records[0]["after"]["destination"], "nova@example.com");
        assert_eq!(records[0]["personal_fields"], json!(["/destination"]));
        assert_eq!(records[1]["after"]["destination"], "nova@example.com");
        assert_eq!(records[1]["personal_fields"], json!(["/destination"]));
        assert_eq!(records[2]["before"]["email"], "dora@example.com");
        assert_eq!(records[2]["after"]["email"], "nova@example.com");
        assert_eq!(
            records[2]["personal_fields"],
            json!(["/name", "/email", "/phone", "/document"])
        );
        let user_id = records[2]["subject_ids"][0].clone();
        for record in &records {
            assert_eq!(record["company_id"], Value::Null);
            assert_eq!(record["subject_ids"], json!([user_id]));
        }
        let audited: Vec<String> = sqlx::query_scalar(
            "SELECT row_to_json(r)::text FROM audit.change_records r
             UNION ALL SELECT row_to_json(r)::text FROM audit.request_records r
             UNION ALL SELECT row_to_json(d)::text FROM notification.deliveries d",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap();
        for text in audited {
            assert!(!text.contains(&code), "{text}");
        }
    }

    #[sqlx::test]
    async fn ac2_a_new_phone_gets_its_code_by_whatsapp(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;

        let pending = ask_contact_change(&api, &token, json!({ "phone": "(14) 97777-6666" })).await;

        assert_eq!(pending["data"]["channel"], "whatsapp");
        assert_eq!(pending["data"]["destination"], "+5514977776666");
        let sent = api.sent_with("contact_change_code").await;
        assert_eq!(sent.len(), 1);
        let code = code_in(&sent[0]);
        assert_eq!(sent[0].channel.as_str(), "whatsapp");
        assert_eq!(sent[0].destination, "+5514977776666");
        assert_eq!(
            sent[0].body,
            format!(
                "{code} é o seu código para confirmar este número na sua conta do Safra. Vale por 10 minutos. Não compartilhe este código."
            )
        );
        let (status, _) = confirm_contact_change(
            &api,
            &token,
            json!({ "phone": "(14) 97777-6666", "code": code }),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        api.dispatcher.deliver_pending().await;
        let (_, _, me) = api.call("GET", "/me", Some(&token), None, None).await;
        assert_eq!(me["data"]["phone"], "+5514977776666");
        assert_eq!(me["data"]["email"], "dora@example.com");
    }

    #[sqlx::test]
    async fn ac8_only_the_code_of_the_last_request_works(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        ask_contact_change(&api, &token, json!({ "email": "primeira@example.com" })).await;
        ask_contact_change(&api, &token, json!({ "email": "segunda@example.com" })).await;
        let sent = api.sent_with("contact_change_code").await;
        assert_eq!(sent.len(), 2);
        let first = sent
            .iter()
            .find(|message| message.destination == "primeira@example.com")
            .unwrap();
        let second = sent
            .iter()
            .find(|message| message.destination == "segunda@example.com")
            .unwrap();

        let (stale, error) = confirm_contact_change(
            &api,
            &token,
            json!({ "email": "primeira@example.com", "code": code_in(first) }),
        )
        .await;
        let (status, _) = confirm_contact_change(
            &api,
            &token,
            json!({ "email": "segunda@example.com", "code": code_in(second) }),
        )
        .await;

        assert_eq!(stale, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error["error"]["code"], "invalid_code");
        assert_eq!(status, StatusCode::OK);
        assert_eq!(email_of_me(&api, &token).await, "segunda@example.com");
    }

    #[sqlx::test]
    async fn ac8_the_last_request_wins_even_when_its_event_is_handled_first(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        ask_contact_change(&api, &token, json!({ "email": "primeira@example.com" })).await;
        ask_contact_change(&api, &token, json!({ "email": "segunda@example.com" })).await;
        sqlx::query(
            "UPDATE outbox.events SET created_at = created_at - interval '1 hour'
             WHERE event_type = 'ContactChangeRequested'
               AND payload->'payload'->>'destination' = 'segunda@example.com'",
        )
        .execute(&api.pool)
        .await
        .unwrap();

        let sent = api.sent_with("contact_change_code").await;

        let order: Vec<&str> = sent
            .iter()
            .map(|message| message.destination.as_str())
            .collect();
        assert_eq!(order, ["segunda@example.com", "primeira@example.com"]);
        let (stale, error) = confirm_contact_change(
            &api,
            &token,
            json!({ "email": "primeira@example.com", "code": code_in(&sent[1]) }),
        )
        .await;
        let (status, body) = confirm_contact_change(
            &api,
            &token,
            json!({ "email": "segunda@example.com", "code": code_in(&sent[0]) }),
        )
        .await;
        assert_eq!(stale, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error["error"]["code"], "invalid_code");
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(email_of_me(&api, &token).await, "segunda@example.com");
    }

    #[sqlx::test]
    async fn ac9_a_contact_taken_before_the_confirmation_is_dropped(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        ask_contact_change(&api, &token, json!({ "email": "ana@example.com" })).await;
        let code = code_in(&api.sent_with("contact_change_code").await[0]);
        confirmed_user_ana(&api).await;

        let (status, _) = confirm_contact_change(
            &api,
            &token,
            json!({ "email": "ana@example.com", "code": code }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(email_of_me(&api, &token).await, "dora@example.com");
        let (pending, dropped): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM party.contact_changes),
                    (SELECT count(*) FROM outbox.events
                     WHERE event_type = 'ActionPerformed'
                       AND payload->'payload'->>'action' = 'party.contact_change.remove')
                    + (SELECT count(*) FROM audit.change_records
                       WHERE action = 'party.contact_change.remove')",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!((pending, dropped), (0, 1));
    }

    #[sqlx::test]
    async fn ac12_a_second_request_within_a_minute_sends_no_second_code(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;

        ask_contact_change(&api, &token, json!({ "email": "nova@example.com" })).await;
        ask_contact_change(&api, &token, json!({ "email": "nova@example.com" })).await;

        assert_eq!(api.sent_with("contact_change_code").await.len(), 1);
    }

    #[sqlx::test]
    async fn ac12_a_sixth_code_within_an_hour_for_the_same_contact_is_not_sent(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;

        for sent in 1..=5 {
            ask_contact_change(&api, &token, json!({ "email": "nova@example.com" })).await;
            assert_eq!(api.sent_with("contact_change_code").await.len(), sent);
            sqlx::query(
                "UPDATE auth.login_codes SET created_at = created_at - interval '2 minutes'",
            )
            .execute(&api.pool)
            .await
            .unwrap();
        }
        let answer = ask_contact_change(&api, &token, json!({ "email": "nova@example.com" })).await;

        assert_eq!(answer["data"]["destination"], "nova@example.com");
        assert_eq!(api.sent_with("contact_change_code").await.len(), 5);
        let pending: i64 = sqlx::query_scalar("SELECT count(*) FROM party.contact_changes")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(pending, 1);
    }

    #[sqlx::test]
    async fn the_contact_change_routes_need_an_allowed_origin_with_the_cookie(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let attempt = |uri: &'static str, origin: Option<&'static str>, body: Value| {
            let mut builder = Request::builder()
                .method("POST")
                .uri(uri)
                .header("content-type", "application/json")
                .header("cookie", format!("session={token}"));
            if let Some(origin) = origin {
                builder = builder.header("origin", origin);
            }
            builder.body(Body::from(body.to_string())).unwrap()
        };

        for (uri, body) in [
            (
                "/me/contact-changes",
                json!({ "email": "nova@example.com" }),
            ),
            (
                "/auth/contact-changes",
                json!({ "email": "nova@example.com", "code": "123456" }),
            ),
        ] {
            for origin in [None, Some("https://evil.example.com")] {
                let response = api
                    .router
                    .clone()
                    .oneshot(attempt(uri, origin, body.clone()))
                    .await
                    .unwrap();

                assert_eq!(response.status(), StatusCode::FORBIDDEN, "{uri}");
            }
        }

        let pending: i64 = sqlx::query_scalar("SELECT count(*) FROM party.contact_changes")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(pending, 0);
        let allowed = api
            .router
            .clone()
            .oneshot(attempt(
                "/me/contact-changes",
                Some("https://app.example.com"),
                json!({ "email": "nova@example.com" }),
            ))
            .await
            .unwrap();
        assert_eq!(allowed.status(), StatusCode::ACCEPTED);
    }

    #[sqlx::test]
    async fn every_subscriber_fails_an_undecodable_payload_without_showing_its_values(
        pool: PgPool,
    ) {
        let config = config(Environment::Production);
        let subscribers = crate::subscribers(&pool, &config, Arc::new(SentMessages::default()));
        let marker = "LEAK-5f3c9a1e-7b2d";
        let keys = [
            "id",
            "user_id",
            "company_id",
            "partner_id",
            "member_id",
            "requested_by",
            "purge_request_id",
            "owner_ids",
            "channel",
            "purpose",
            "destination",
            "email",
            "phone",
            "name",
            "code",
            "expires_at",
            "occurred_at",
            "purge_at",
            "confirmation_channel",
        ];
        let object: serde_json::Map<String, Value> = keys
            .iter()
            .map(|key| (key.to_string(), json!(marker)))
            .collect();

        assert!(subscribers.len() >= 20);
        for subscriber in subscribers {
            for payload in [json!(marker), Value::Object(object.clone())] {
                let mut envelope = shared_kernel::events::EventEnvelope::new(
                    &Caller::system(None),
                    &shared_kernel::events::UserConfirmed {
                        user_id: Uuid::now_v7(),
                    },
                );
                envelope.event_type = subscriber.event_type().to_string();
                envelope.payload = payload;

                let error = subscriber
                    .handle(&envelope)
                    .await
                    .expect_err(subscriber.name())
                    .to_string();

                assert!(!error.contains(marker), "{}: {error}", subscriber.name());
            }
        }
    }

    #[sqlx::test]
    async fn removing_a_user_ends_their_sessions(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;

        let (status, _, _) = api.call("DELETE", "/me", Some(&token), None, None).await;
        assert_eq!(status, StatusCode::OK);

        let _: Uuid = api
            .after_delivery("SELECT id FROM auth.sessions WHERE ended_at IS NOT NULL")
            .await;
        let (status, _, _) = api.call("GET", "/me", Some(&token), None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}
