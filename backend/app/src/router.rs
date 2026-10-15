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

use crate::adapters::PartyUserDirectory;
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
        .copied()
        .collect()
}

fn api_routes(pool: PgPool, config: &Config) -> Router {
    let catalog = permission_catalog();
    let users = Arc::new(PartyUserDirectory::new(pool.clone()));

    Router::new()
        .route("/permissions", get(permissions))
        .with_state(catalog.clone())
        .merge(company_kind::serving(
            party::router(pool.clone(), catalog.clone()),
            party::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            auth::router(pool, catalog, config.auth.clone(), users),
            auth::COMPANY_KINDS,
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
            party::PERMISSIONS.len() + auth::PERMISSIONS.len() + notification::PERMISSIONS.len()
        );
        assert!(catalog.contains(&"member:create"));
        assert!(catalog.contains(&"integration_key:create"));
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
            "SELECT payload->'payload' FROM outbox.events
             WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'action' IN ('party.member.register', 'notification.delivery.register')
               AND payload->'payload'->'after'->>'template' IS DISTINCT FROM 'sign_up_code'
             ORDER BY id",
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
            assert_eq!(audit["actor"], json!({ "kind": "system" }));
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
                "SELECT payload->'payload' FROM outbox.events
                 WHERE event_type = 'RequestHandled'
                   AND payload->'payload'->>'route' = '/partners/{id}'",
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
                "SELECT payload->'payload' FROM outbox.events
                 WHERE event_type = 'RequestHandled' AND (payload->'payload'->>'status')::int = 401",
            )
            .await;
        assert_eq!(record["route"], "/partners/{id}");
        assert_eq!(record["params"]["path"]["id"], id.to_string());
        assert_eq!(record["actor"], json!({ "kind": "anonymous" }));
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
