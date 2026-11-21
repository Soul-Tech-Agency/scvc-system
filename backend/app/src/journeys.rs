use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{HeaderValue, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, LoginCodeRequested};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::adapters::{
    PartyCompanyDirectory, PartyMembershipDirectory, PartyPartnerDirectory,
    PartyRecipientDirectory, PartyUserDirectory,
};
use crate::config::{AppEnv, ClientIpHeader, Config};
use crate::dispatcher::Dispatcher;
use crate::middleware::{
    self, AuthAuthenticator, Middleware, PartyCompanyAccess, PgAuditSink, restrict_to_kinds,
};

const ORIGIN: &str = "https://app.example.com";

#[derive(Default)]
struct Codes {
    sent: Mutex<Vec<(String, String)>>,
}

#[async_trait]
impl EventSubscriber for Codes {
    fn name(&self) -> &'static str {
        "journeys.LoginCodeRequested"
    }

    fn event_type(&self) -> &'static str {
        LoginCodeRequested::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let code = event.decode::<LoginCodeRequested>()?;
        self.sent
            .lock()
            .unwrap()
            .push((code.destination, code.code));
        Ok(())
    }
}

struct World {
    pool: PgPool,
    app: Router,
    dispatcher: Dispatcher,
    codes: Arc<Codes>,
}

fn config() -> Config {
    Config {
        database_url: "postgres://localhost/unused".into(),
        database_max_connections: 20,
        bind_address: "127.0.0.1:8080".parse().unwrap(),
        app_env: AppEnv::Development,
        app_name: "Armazém".into(),
        allowed_origins: vec![HeaderValue::from_static(ORIGIN)],
        client_ip_header: ClientIpHeader::XForwardedFor,
        auth_code_secret: vec![7; 32],
        messaging: None,
    }
}

async fn world(pool: PgPool) -> World {
    party::migrate(&pool).await.unwrap();
    auth::migrate(&pool).await.unwrap();
    notification::migrate(&pool).await.unwrap();
    audit::migrate(&pool).await.unwrap();
    inventory::migrate(&pool).await.unwrap();
    audit::ensure_partitions_usecase(pool.clone())
        .handle(
            &shared_kernel::Caller::system(None),
            audit::EnsurePartitionsRequest,
        )
        .await
        .unwrap();

    let config = config();
    let auth_config = crate::auth_config(&config).unwrap();
    let gateway = crate::message_gateway(&config).unwrap();
    let catalog = crate::permission_catalog();
    let users: Arc<dyn auth::UserDirectory> = Arc::new(PartyUserDirectory::new(pool.clone()));
    let modules = Router::new()
        .merge(restrict_to_kinds(
            party::router(pool.clone(), catalog.clone()),
            party::COMPANY_KINDS,
        ))
        .merge(restrict_to_kinds(
            auth::router(pool.clone(), users, catalog, auth_config.clone()),
            auth::COMPANY_KINDS,
        ))
        .merge(restrict_to_kinds(
            audit::router(pool.clone()),
            audit::COMPANY_KINDS,
        ))
        .merge(restrict_to_kinds(
            inventory::router(
                pool.clone(),
                Arc::new(PartyPartnerDirectory::new(pool.clone())),
                Arc::new(PartyMembershipDirectory::new(pool.clone())),
                Arc::new(PartyCompanyDirectory::new(pool.clone())),
            ),
            inventory::COMPANY_KINDS,
        ))
        .fallback(|| async { middleware::not_found() });
    let app = Middleware::new(
        &config,
        Arc::new(PgAuditSink::new(pool.clone())),
        Arc::new(AuthAuthenticator::new(pool.clone())),
        Arc::new(PartyCompanyAccess::new(pool.clone())),
        auth::expired_session_cookie(),
    )
    .apply(modules);

    let codes = Arc::new(Codes::default());
    let mut subscribers = party::subscribers(pool.clone());
    subscribers.extend(auth::subscribers(pool.clone(), auth_config));
    subscribers.extend(notification::subscribers(
        pool.clone(),
        gateway,
        Arc::new(PartyRecipientDirectory::new(pool.clone())),
        notification::NotificationConfig {
            app_name: config.app_name.clone(),
        },
    ));
    subscribers.extend(audit::subscribers(pool.clone()));
    subscribers.push(codes.clone());

    World {
        dispatcher: Dispatcher::new(pool.clone(), subscribers),
        pool,
        app,
        codes,
    }
}

impl World {
    async fn drain(&self) {
        self.dispatcher.drain().await.unwrap();
        self.dispatcher.drain().await.unwrap();
        let failed: Vec<(String, Option<String>)> = sqlx::query_as(
            "SELECT event_type, last_error FROM outbox.events WHERE attempts > 0 OR failed_at IS NOT NULL",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        assert!(failed.is_empty(), "events failed: {failed:?}");
    }

    async fn send(
        &self,
        method: &str,
        uri: &str,
        session: Option<&str>,
        company: Option<Uuid>,
        body: Option<Value>,
    ) -> (StatusCode, Option<String>, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("x-forwarded-for", "203.0.113.10")
            .header("user-agent", "journeys")
            .header("origin", ORIGIN);
        if let Some(token) = session {
            request = request.header("cookie", format!("session={token}"));
        }
        if let Some(id) = company {
            request = request.header("x-company-id", id.to_string());
        }
        let request = match body {
            Some(body) => request
                .header("content-type", "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        }
        .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let cookie = response
            .headers()
            .get("set-cookie")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("session="))
            .and_then(|value| value.split(';').next())
            .map(str::to_string);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, cookie, value)
    }

    fn code_for(&self, destination: &str) -> String {
        self.codes
            .sent
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|(to, _)| to == destination)
            .map(|(_, code)| code.clone())
            .unwrap()
    }

    async fn sign_up(
        &self,
        name: &str,
        email: &str,
        phone: &str,
        document: &str,
    ) -> (Uuid, String) {
        let (status, _, body) = self
            .send(
                "POST",
                "/users",
                None,
                None,
                Some(json!({
                    "name": name,
                    "email": email,
                    "phone": phone,
                    "document": document,
                    "confirmation_channel": "email",
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let user_id: Uuid = body["data"]["id"].as_str().unwrap().parse().unwrap();
        self.drain().await;
        let code = self.code_for(email);
        let (status, cookie, body) = self
            .send(
                "POST",
                "/auth/sessions",
                None,
                None,
                Some(json!({ "contact": email, "code": code })),
            )
            .await;
        assert!(status.is_success(), "{status} {body}");
        self.drain().await;
        (user_id, cookie.unwrap())
    }

    async fn deliveries(&self, user_id: Uuid) -> Vec<(String, String)> {
        sqlx::query_as(
            "SELECT channel, template FROM notification.deliveries WHERE user_id = $1 ORDER BY sent_at, id",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn codes_go_through_notification_and_every_request_and_change_is_audited(pool: PgPool) {
    let world = world(pool).await;

    let (ana, session) = world
        .sign_up(
            "Ana Souza",
            "ana@example.com",
            "+5514999990001",
            "529.982.247-25",
        )
        .await;
    let (status, _, _) = world
        .send(
            "POST",
            "/auth/codes",
            None,
            None,
            Some(json!({ "contact": "+5514999990001" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    world.drain().await;

    assert_eq!(
        world.deliveries(ana).await,
        vec![
            ("email".to_string(), "sign_up_code".to_string()),
            ("whatsapp".to_string(), "login_code".to_string()),
        ]
    );
    let confirmed: bool =
        sqlx::query_scalar("SELECT confirmed_at IS NOT NULL FROM party.users WHERE id = $1")
            .bind(ana)
            .fetch_one(&world.pool)
            .await
            .unwrap();
    assert!(confirmed);

    let anonymous_session: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit.request_records \
         WHERE route = '/auth/sessions' AND method = 'POST' AND actor_kind = 'anonymous' AND status = 201",
    )
    .fetch_one(&world.pool)
    .await
    .unwrap();
    let signed_up: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit.request_records WHERE route = '/users' AND method = 'POST' AND status = 201",
    )
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!((anonymous_session, signed_up), (1, 1));

    let modules: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT split_part(action, '.', 1) FROM audit.change_records ORDER BY 1",
    )
    .fetch_all(&world.pool)
    .await
    .unwrap();
    assert!(modules.contains(&"party".to_string()), "{modules:?}");
    assert!(modules.contains(&"auth".to_string()), "{modules:?}");
    assert!(modules.contains(&"notification".to_string()), "{modules:?}");

    let recorded: String = sqlx::query_scalar(
        "SELECT string_agg(coalesce(before::text, '') || coalesce(after::text, '') || params_text, ' ') FROM ( \
           SELECT before, after, '' AS params_text FROM audit.change_records \
           UNION ALL SELECT NULL, NULL, params::text FROM audit.request_records) r",
    )
    .fetch_one(&world.pool)
    .await
    .unwrap();
    let code = world.code_for("ana@example.com");
    assert!(!recorded.contains(&code));
    assert!(!recorded.contains(&session));
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_movement_publishes_movement_registered_and_is_audited_with_its_cost(pool: PgPool) {
    let world = world(pool).await;
    let (ana, session) = world
        .sign_up(
            "Ana Souza",
            "ana@example.com",
            "+5514999990001",
            "529.982.247-25",
        )
        .await;
    let (status, _, body) = world
        .send(
            "POST",
            "/companies",
            Some(&session),
            None,
            Some(json!({ "name": "Fazenda Boa Vista", "document": "11.222.333/0001-81", "kind": "farm" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let company: Uuid = body["data"]["id"].as_str().unwrap().parse().unwrap();
    let (status, _, body) = world
        .send(
            "POST",
            "/products",
            Some(&session),
            Some(company),
            Some(json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let product = body["data"]["id"].as_str().unwrap().to_string();

    for movement in [
        json!({ "kind": "entry", "product_id": product, "quantity": 2_000_000, "cost": 1_200_000 }),
        json!({ "kind": "entry", "product_id": product, "quantity": 1_000_000, "cost": 630_000 }),
        json!({ "kind": "exit", "product_id": product, "quantity": 1_200_000 }),
    ] {
        let (status, _, body) = world
            .send(
                "POST",
                "/movements",
                Some(&session),
                Some(company),
                Some(movement),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    world.drain().await;

    let published: Vec<Value> = sqlx::query_scalar(
        "SELECT payload->'payload' FROM outbox.events WHERE event_type = 'MovementRegistered' ORDER BY created_at, id",
    )
    .fetch_all(&world.pool)
    .await
    .unwrap();
    assert_eq!(published.len(), 3);
    assert_eq!(published[2]["kind"], "exit");
    assert_eq!(published[2]["category"], "fuel");
    assert_eq!(published[2]["company_id"], company.to_string());
    assert_eq!(published[2]["changes"][0]["delta"], -1_200_000);

    let exit: Value = sqlx::query_scalar(
        "SELECT after FROM audit.change_records \
         WHERE action = 'inventory.movement.register' AND after->>'kind' = 'exit' AND company_id = $1",
    )
    .bind(company)
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(exit["lines"][0]["cost"], -732_000);

    let request: (String, Option<Uuid>, Option<Uuid>) = sqlx::query_as(
        "SELECT actor_kind, actor_id, company_id FROM audit.request_records \
         WHERE route = '/movements' AND method = 'POST' LIMIT 1",
    )
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(request, ("user".to_string(), Some(ana), Some(company)));

    let (status, _, body) = world
        .send(
            "GET",
            "/change-records?entity=movement",
            Some(&session),
            Some(company),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["meta"]["total"], 3);
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_user_purge_anonymizes_the_audit_and_deletes_the_deliveries(pool: PgPool) {
    let world = world(pool).await;
    let (bia, session) = world
        .sign_up(
            "Bia Lima",
            "bia@example.com",
            "+5514999990002",
            "111.444.777-35",
        )
        .await;
    assert!(!world.deliveries(bia).await.is_empty());
    let (status, _, body) = world
        .send(
            "PATCH",
            "/me",
            Some(&session),
            None,
            Some(json!({ "name": "Beatriz Lima" })),
        )
        .await;
    assert!(status.is_success(), "{status} {body}");
    world.drain().await;
    let before: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM audit.request_records WHERE actor_id = $1), \
                (SELECT count(*) FROM audit.change_records WHERE subject_ids @> ARRAY[$1])",
    )
    .bind(bia)
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert!(before.0 > 0 && before.1 > 0, "{before:?}");

    let (status, _, body) = world
        .send("POST", "/me/purge", Some(&session), None, None)
        .await;
    assert!(status.is_success(), "{status} {body}");
    world.drain().await;

    assert!(world.deliveries(bia).await.is_empty());
    let as_actor: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit.request_records WHERE actor_id = $1")
            .bind(bia)
            .fetch_one(&world.pool)
            .await
            .unwrap();
    let as_subject: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit.change_records WHERE actor_id = $1 OR subject_ids @> ARRAY[$1]",
    )
    .bind(bia)
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!((as_actor, as_subject), (0, 0));
    let leaked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit.change_records \
         WHERE coalesce(before::text, '') || coalesce(after::text, '') ~ '(bia@example|Beatriz|Bia Lima|99990002|11144477735)'",
    )
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(leaked, 0);
    let anonymized: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit.request_records WHERE anonymized_at IS NOT NULL AND ip IS NULL AND user_agent IS NULL",
    )
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert!(anonymized > 0);
    let purged: Vec<String> = sqlx::query_scalar("SELECT kind FROM audit.purged_subjects")
        .fetch_all(&world.pool)
        .await
        .unwrap();
    assert_eq!(purged, vec!["user".to_string()]);
}
