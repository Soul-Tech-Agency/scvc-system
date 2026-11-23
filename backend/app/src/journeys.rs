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

use crate::config::{AppEnv, ClientIpHeader, Config};
use crate::dispatcher::Dispatcher;
use crate::middleware::{AuthAuthenticator, Middleware, PartyCompanyAccess, PgAuditSink};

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

#[derive(Default)]
struct Movements {
    payloads: Mutex<Vec<Value>>,
}

#[async_trait]
impl EventSubscriber for Movements {
    fn name(&self) -> &'static str {
        "journeys.MovementRegistered"
    }

    fn event_type(&self) -> &'static str {
        "MovementRegistered"
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.payloads.lock().unwrap().push(event.payload.clone());
        Ok(())
    }
}

struct World {
    pool: PgPool,
    app: Router,
    dispatcher: Dispatcher,
    codes: Arc<Codes>,
    movements: Arc<Movements>,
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
    weighing::migrate(&pool).await.unwrap();
    finance::migrate(&pool).await.unwrap();
    dashboard::migrate(&pool).await.unwrap();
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
    let modules = crate::modules(&pool, &auth_config);
    let app = Middleware::new(
        &config,
        Arc::new(PgAuditSink::new(pool.clone())),
        Arc::new(AuthAuthenticator::new(pool.clone())),
        Arc::new(PartyCompanyAccess::new(pool.clone())),
        auth::expired_session_cookie(),
    )
    .apply(modules);

    let codes = Arc::new(Codes::default());
    let mut subscribers = crate::subscribers(&pool, auth_config, gateway, config.app_name.clone());
    subscribers.push(codes.clone());
    let movements = Arc::new(Movements::default());
    subscribers.push(movements.clone());

    World {
        dispatcher: Dispatcher::new(pool.clone(), subscribers),
        pool,
        app,
        codes,
        movements,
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

    let published = world.movements.payloads.lock().unwrap().clone();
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
        .send(
            "POST",
            "/me/purge",
            Some(&session),
            None,
            Some(json!({ "channel": "whatsapp" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let purge_request_id = body["data"]["id"].clone();
    world.drain().await;
    let code = world.code_for("+5514999990002");
    let (status, _, body) = world
        .send(
            "POST",
            "/auth/user-purge-confirmations",
            Some(&session),
            None,
            Some(json!({ "purge_request_id": purge_request_id, "code": code })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    world.drain().await;
    let (status, _, body) = world.send("GET", "/me", Some(&session), None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["purge_request"]["status"], "scheduled");
    let (status, _, body) = world
        .send("DELETE", "/me", Some(&session), None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    world.drain().await;
    sqlx::query("UPDATE party.user_purge_requests SET purge_at = now() - interval '1 minute'")
        .execute(&world.pool)
        .await
        .unwrap();
    let started =
        party::start_scheduled_user_purges_usecase(world.pool.clone(), crate::permission_catalog())
            .handle(
                &shared_kernel::Caller::system(None),
                party::StartScheduledUserPurgesRequest,
            )
            .await
            .unwrap();
    assert_eq!(started.purged, 1);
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

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn an_own_purge_is_confirmed_canceled_and_a_throttled_new_request_has_no_working_code(
    pool: PgPool,
) {
    let world = world(pool).await;
    let (bia, session) = world
        .sign_up(
            "Bia Lima",
            "bia@example.com",
            "+5514999990002",
            "111.444.777-35",
        )
        .await;
    let (status, _, first) = world
        .send(
            "POST",
            "/me/purge",
            Some(&session),
            None,
            Some(json!({ "channel": "whatsapp" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{first}");
    assert_eq!(first["data"]["status"], "awaiting_code");
    assert_eq!(first["data"]["purge_at"], Value::Null);
    world.drain().await;
    let code = world.code_for("+5514999990002");

    let (status, _, second) = world
        .send(
            "POST",
            "/me/purge",
            Some(&session),
            None,
            Some(json!({ "channel": "whatsapp" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{second}");
    world.drain().await;
    let (status, _, body) = world
        .send(
            "POST",
            "/auth/user-purge-confirmations",
            Some(&session),
            None,
            Some(json!({ "purge_request_id": second["data"]["id"], "code": code })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "invalid_code");
    let (status, _, body) = world
        .send(
            "POST",
            "/auth/user-purge-confirmations",
            Some(&session),
            None,
            Some(json!({ "purge_request_id": first["data"]["id"], "code": code })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    world.drain().await;
    let open: Vec<String> = sqlx::query_scalar("SELECT status FROM party.user_purge_requests")
        .fetch_all(&world.pool)
        .await
        .unwrap();
    assert_eq!(open, vec!["awaiting_code".to_string()]);

    sqlx::query("DELETE FROM auth.login_codes")
        .execute(&world.pool)
        .await
        .unwrap();
    let (status, _, third) = world
        .send(
            "POST",
            "/me/purge",
            Some(&session),
            None,
            Some(json!({ "channel": "whatsapp" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{third}");
    world.drain().await;
    let code = world.code_for("+5514999990002");
    let (status, _, confirmed) = world
        .send(
            "POST",
            "/auth/user-purge-confirmations",
            Some(&session),
            None,
            Some(json!({ "purge_request_id": third["data"]["id"], "code": code })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{confirmed}");
    assert_eq!(confirmed["data"]["purge_request_id"], third["data"]["id"]);
    assert!(confirmed["data"]["confirmed_at"].is_string());
    world.drain().await;
    let (_, _, me) = world.send("GET", "/me", Some(&session), None, None).await;
    assert_eq!(me["data"]["purge_request"]["status"], "scheduled");
    let hours: f64 = sqlx::query_scalar(
        "SELECT (extract(epoch FROM purge_at - now()) / 3600)::float8 FROM party.user_purge_requests",
    )
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert!((23.0..=24.0).contains(&hours), "{hours}");

    let (status, _, canceled) = world
        .send("POST", "/me/purge/cancel", Some(&session), None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{canceled}");
    assert_eq!(canceled["data"]["status"], "canceled");
    let (status, _, body) = world
        .send("POST", "/me/purge/cancel", Some(&session), None, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"]["code"], "not_found");
    let (_, _, me) = world.send("GET", "/me", Some(&session), None, None).await;
    assert_eq!(me["data"]["purge_request"], Value::Null);
    sqlx::query("UPDATE party.user_purge_requests SET purge_at = now() - interval '1 minute'")
        .execute(&world.pool)
        .await
        .ok();
    let started =
        party::start_scheduled_user_purges_usecase(world.pool.clone(), crate::permission_catalog())
            .handle(
                &shared_kernel::Caller::system(None),
                party::StartScheduledUserPurgesRequest,
            )
            .await
            .unwrap();
    assert_eq!((started.purged, started.canceled), (0, 0));
    let exists: i64 = sqlx::query_scalar("SELECT count(*) FROM party.users WHERE id = $1")
        .bind(bia)
        .fetch_one(&world.pool)
        .await
        .unwrap();
    assert_eq!(exists, 1);
}

async fn ok(
    world: &World,
    method: &str,
    uri: &str,
    session: &str,
    company: Uuid,
    body: Option<Value>,
) -> Value {
    let (status, _, response) = world
        .send(method, uri, Some(session), Some(company), body)
        .await;
    assert!(status.is_success(), "{method} {uri}: {status} {response}");
    response
}

fn id_of(value: &Value) -> String {
    value.as_str().unwrap().to_string()
}

async fn balance(world: &World, company: Uuid, owner: Option<&str>) -> i64 {
    sqlx::query_scalar(
        "SELECT COALESCE(sum(quantity), 0)::BIGINT FROM inventory.stock_balances \
         WHERE company_id = $1 AND owner_id IS NOT DISTINCT FROM $2::UUID",
    )
    .bind(company)
    .bind(owner.map(|o| o.parse::<Uuid>().unwrap()))
    .fetch_one(&world.pool)
    .await
    .unwrap()
}

async fn ticket_stock(world: &World) {
    crate::jobs::Job::run(&crate::jobs::TicketStockJob::new(
        weighing::request_ticket_stock_usecase(world.pool.clone()),
    ))
    .await
    .unwrap();
    for _ in 0..3 {
        world.drain().await;
    }
}

#[allow(clippy::too_many_arguments)]
fn ticket(
    scale: &str,
    external_id: &str,
    direction: &str,
    tare: i32,
    gross: i32,
    at: &str,
    participants: Value,
) -> Value {
    json!({
        "scale_id": scale,
        "external_id": external_id,
        "scale_code": external_id,
        "direction": direction,
        "tare_weight_kg": tare,
        "gross_weight_kg": gross,
        "first_weighing_at": at,
        "second_weighing_at": at,
        "product": { "external_id": "SOJA", "name": "SOJA" },
        "participants": participants,
    })
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_ticket_reaches_the_stock_and_finance_and_a_purchase_moves_the_grain(pool: PgPool) {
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
            Some(json!({ "name": "Cerealista Boa Vista", "document": "11.222.333/0001-81", "kind": "grain_merchant" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let company: Uuid = body["data"]["id"].as_str().unwrap().parse().unwrap();
    let s = session.as_str();

    let soy = id_of(
        &ok(&world, "POST", "/products", s, company, Some(json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" })))
            .await["data"]["id"],
    );
    let harvest = id_of(
        &ok(&world, "POST", "/harvests", s, company, Some(json!({ "name": "Soja 2025/26", "crop": "soybean", "starts_on": "2025-09-01", "ends_on": "2026-08-31" })))
            .await["data"]["id"],
    );
    let joao = id_of(
        &ok(&world, "POST", "/partners", s, company, Some(json!({ "name": "João Lima", "phone": "+5514999990002", "document": "111.444.777-35", "types": ["producer"] })))
            .await["data"]["id"],
    );
    let buyer = id_of(
        &ok(&world, "POST", "/partners", s, company, Some(json!({ "name": "Pedro Alves", "phone": "+5514999990003", "document": "390.533.447-05", "types": ["customer"] })))
            .await["data"]["id"],
    );
    ok(
        &world,
        "PATCH",
        "/finance/settings",
        s,
        company,
        Some(json!({ "drying_cleaning_fee_per_sack": 250 })),
    )
    .await;
    let scale = id_of(
        &ok(
            &world,
            "POST",
            "/scales",
            s,
            company,
            Some(json!({ "name": "Balança da matriz", "responsible_user_id": ana })),
        )
        .await["data"]["id"],
    );

    let inbound = ok(
        &world,
        "POST",
        "/tickets",
        s,
        company,
        Some(ticket(
            &scale,
            "T1",
            "inbound",
            15_000,
            51_000,
            "2026-03-10T10:00:00-03:00",
            json!([{ "partner_type": "producer", "external_id": "J1", "name": "JOAO" }]),
        )),
    )
    .await;
    assert_eq!(
        inbound["data"]["stock_status"], "awaiting_links",
        "{inbound}"
    );
    let product_alias = id_of(&inbound["data"]["product"]["alias_id"]);
    let joao_alias = id_of(&inbound["data"]["participants"][0]["alias_id"]);
    ok(
        &world,
        "PATCH",
        &format!("/product-aliases/{product_alias}"),
        s,
        company,
        Some(json!({ "product_id": soy })),
    )
    .await;
    ok(
        &world,
        "PATCH",
        &format!("/participant-aliases/{joao_alias}"),
        s,
        company,
        Some(json!({ "partner_id": joao })),
    )
    .await;
    ticket_stock(&world).await;

    let inbound_id = id_of(&inbound["data"]["id"]);
    let posted = ok(
        &world,
        "GET",
        &format!("/tickets/{inbound_id}"),
        s,
        company,
        None,
    )
    .await;
    assert_eq!(posted["data"]["stock_status"], "posted", "{posted}");
    assert_eq!(balance(&world, company, Some(&joao)).await, 36_000_000);

    let outbound = ok(
        &world,
        "POST",
        "/tickets",
        s,
        company,
        Some(ticket(
            &scale,
            "T2",
            "outbound",
            15_000,
            33_000,
            "2026-03-11T10:00:00-03:00",
            json!([{ "partner_type": "producer", "external_id": "J1", "name": "JOAO" }]),
        )),
    )
    .await;
    assert_eq!(outbound["data"]["stock_status"], "requested", "{outbound}");
    ticket_stock(&world).await;

    let withdrawals = ok(&world, "GET", "/withdrawals", s, company, None).await;
    assert_eq!(withdrawals["meta"]["total"], 1, "{withdrawals}");
    let withdrawal = &withdrawals["data"][0];
    assert_eq!(withdrawal["producer_id"], joao.as_str());
    assert_eq!(withdrawal["quantity"], 18_000_000);
    assert_eq!(withdrawal["harvest_id"], harvest.as_str());
    assert_eq!(withdrawal["status"], "priced", "{withdrawal}");
    let fee: i64 = sqlx::query_scalar(
        "SELECT sum(i.amount)::BIGINT FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id \
         WHERE t.company_id = $1 AND t.origin = 'withdrawal'",
    )
    .bind(company)
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(fee, 75_000);

    ok(&world, "POST", "/board-prices", s, company, Some(json!({ "product_id": soy, "effective_at": "2026-03-10T08:00:00-03:00", "price_per_sack": 5_900 }))).await;
    let purchase = ok(
        &world,
        "POST",
        "/purchases",
        s,
        company,
        Some(json!({ "producer_id": joao, "product_id": soy, "quantity": 6_000_000, "purchased_on": "2026-03-12", "harvest_id": harvest, "spot_price": { "premium": 200 } })),
    )
    .await;
    assert_eq!(purchase["data"]["status"], "priced", "{purchase}");
    for _ in 0..3 {
        world.drain().await;
    }
    assert_eq!(balance(&world, company, Some(&joao)).await, 12_000_000);
    assert_eq!(balance(&world, company, None).await, 6_000_000);
    let purpose: String = sqlx::query_scalar(
        "SELECT transfer_purpose FROM inventory.movements WHERE company_id = $1 AND kind = 'transfer'",
    )
    .bind(company)
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(purpose, "purchase");
    let purchase_id = id_of(&purchase["data"]["id"]);
    let after = ok(
        &world,
        "GET",
        &format!("/purchases/{purchase_id}"),
        s,
        company,
        None,
    )
    .await;
    assert_eq!(after["data"]["status"], "priced", "{after}");

    let sold = ok(
        &world,
        "POST",
        "/tickets",
        s,
        company,
        Some(ticket(
            &scale,
            "T3",
            "outbound",
            15_000,
            18_000,
            "2026-03-13T10:00:00-03:00",
            json!([
                { "partner_type": "producer", "external_id": "EMP", "name": "ARMAZEM" },
                { "partner_type": "customer", "external_id": "C1", "name": "PEDRO" }
            ]),
        )),
    )
    .await;
    let aliases: Vec<(String, String)> = sold["data"]["participants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (id_of(&p["partner_type"]), id_of(&p["alias_id"])))
        .collect();
    for (partner_type, alias) in &aliases {
        let link = if partner_type == "producer" {
            json!({ "own_stock": true })
        } else {
            json!({ "partner_id": buyer })
        };
        ok(
            &world,
            "PATCH",
            &format!("/participant-aliases/{alias}"),
            s,
            company,
            Some(link),
        )
        .await;
    }
    ticket_stock(&world).await;

    let sales = ok(&world, "GET", "/sales", s, company, None).await;
    assert_eq!(sales["meta"]["total"], 1, "{sales}");
    let sale = &sales["data"][0];
    assert_eq!(sale["buyer_id"], buyer.as_str());
    assert_eq!(sale["quantity"], 3_000_000);
    assert_eq!(sale["status"], "pending", "{sale}");
    assert_eq!(sale["ticket_id"], sold["data"]["id"]);
    assert_eq!(balance(&world, company, None).await, 3_000_000);

    let outbound_id = id_of(&outbound["data"]["id"]);
    ok(
        &world,
        "POST",
        &format!("/tickets/{outbound_id}/revert"),
        s,
        company,
        None,
    )
    .await;
    for _ in 0..3 {
        world.drain().await;
    }
    let reverted = ok(
        &world,
        "GET",
        &format!("/tickets/{outbound_id}"),
        s,
        company,
        None,
    )
    .await;
    assert_eq!(reverted["data"]["stock_status"], "reverted", "{reverted}");
    assert_eq!(balance(&world, company, Some(&joao)).await, 30_000_000);
    let withdrawals = ok(&world, "GET", "/withdrawals", s, company, None).await;
    assert_eq!(
        withdrawals["data"][0]["status"], "canceled",
        "{withdrawals}"
    );
    let receivables: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.titles WHERE company_id = $1 AND origin = 'withdrawal' AND deleted_at IS NULL",
    )
    .bind(company)
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(receivables, 0);
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_farm_has_finance_but_not_the_scale(pool: PgPool) {
    let world = world(pool).await;
    let (_, session) = world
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
    let farm: Uuid = body["data"]["id"].as_str().unwrap().parse().unwrap();

    for uri in ["/tickets", "/scales", "/participant-aliases"] {
        let (status, _, body) = world
            .send("GET", uri, Some(&session), Some(farm), None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}: {body}");
        assert_eq!(body["error"]["code"], "not_found");
    }
    for uri in ["/accounts", "/finance/settings", "/withdrawals"] {
        let (status, _, body) = world
            .send("GET", uri, Some(&session), Some(farm), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
    }
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_partner_who_owns_stock_is_purged_only_after_the_stock_leaves(pool: PgPool) {
    let world = world(pool).await;
    let (_, session) = world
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
            Some(json!({ "name": "Cerealista Boa Vista", "document": "11.222.333/0001-81", "kind": "grain_merchant" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let company: Uuid = body["data"]["id"].as_str().unwrap().parse().unwrap();
    let s = session.as_str();
    let soy = id_of(
        &ok(&world, "POST", "/products", s, company, Some(json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" })))
            .await["data"]["id"],
    );
    let harvest = id_of(
        &ok(&world, "POST", "/harvests", s, company, Some(json!({ "name": "Soja 2025/26", "crop": "soybean", "starts_on": "2025-09-01", "ends_on": "2026-08-31" })))
            .await["data"]["id"],
    );
    let joao = id_of(
        &ok(&world, "POST", "/partners", s, company, Some(json!({ "name": "João Lima", "phone": "+5514999990002", "document": "111.444.777-35", "types": ["producer"] })))
            .await["data"]["id"],
    );
    ok(
        &world,
        "POST",
        "/movements",
        s,
        company,
        Some(json!({ "kind": "entry", "product_id": soy, "owner_id": joao, "harvest_id": harvest, "quantity": 30_000 })),
    )
    .await;

    let purge = format!("/partners/{joao}/purge");
    let (status, _, body) = world
        .send("POST", &purge, Some(s), Some(company), None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "partner_has_stock");

    ok(
        &world,
        "POST",
        "/movements",
        s,
        company,
        Some(json!({ "kind": "exit", "product_id": soy, "owner_id": joao, "harvest_id": harvest, "quantity": 30_000 })),
    )
    .await;
    assert_eq!(balance(&world, company, Some(&joao)).await, 0);
    ok(
        &world,
        "DELETE",
        &format!("/partners/{joao}"),
        s,
        company,
        None,
    )
    .await;
    let (status, _, body) = world
        .send(
            "GET",
            &format!("/partners?ids={joao},{}", Uuid::now_v7()),
            Some(s),
            Some(company),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["meta"]["total"], 1);
    assert_eq!(body["data"][0]["name"], "João Lima");
    assert!(body["data"][0]["deleted_at"].is_string());
    let (status, _, body) = world
        .send("GET", "/partners?ids=abc", Some(s), Some(company), None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["field"], "ids");

    ok(&world, "POST", &purge, s, company, None).await;
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn each_confirmed_code_verifies_only_its_own_contact(pool: PgPool) {
    let world = world(pool).await;
    let (ana, _) = world
        .sign_up(
            "Ana Souza",
            "ana@example.com",
            "+5514999990001",
            "529.982.247-25",
        )
        .await;
    let verified = |world: &World| {
        let pool = world.pool.clone();
        async move {
            sqlx::query_as::<_, (bool, bool)>(
                "SELECT email_verified_at IS NOT NULL, phone_verified_at IS NOT NULL \
                 FROM party.users WHERE id = $1",
            )
            .bind(ana)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    assert_eq!(verified(&world).await, (true, false));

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
    let code = world.code_for("+5514999990001");
    let (status, _, body) = world
        .send(
            "POST",
            "/auth/sessions",
            None,
            None,
            Some(json!({ "contact": "+5514999990001", "code": code })),
        )
        .await;
    assert!(status.is_success(), "{status} {body}");
    world.drain().await;
    assert_eq!(verified(&world).await, (true, true));

    let records: Vec<Value> = sqlx::query_scalar(
        "SELECT after FROM audit.change_records WHERE action = 'party.user.verify_contact' \
         ORDER BY occurred_at",
    )
    .fetch_all(&world.pool)
    .await
    .unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0]["channel"], "email");
    assert_eq!(records[1]["channel"], "whatsapp");
    let text = Value::Array(records).to_string();
    assert!(!text.contains("ana@example.com"));
    assert!(!text.contains("5514999990001"));
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_key_gets_no_new_permission_of_another_company_kind(pool: PgPool) {
    let world = world(pool).await;
    let (_, session) = world
        .sign_up(
            "Ana Souza",
            "ana@example.com",
            "+5514999990001",
            "529.982.247-25",
        )
        .await;
    let mut companies = Vec::new();
    for (name, document, kind) in [
        ("Fazenda Boa Vista", "11.222.333/0001-81", "farm"),
        ("Cerealista Vale", "11.444.777/0001-61", "grain_merchant"),
    ] {
        let (status, _, body) = world
            .send(
                "POST",
                "/companies",
                Some(&session),
                None,
                Some(json!({ "name": name, "document": document, "kind": kind })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        companies.push(
            body["data"]["id"]
                .as_str()
                .unwrap()
                .parse::<Uuid>()
                .unwrap(),
        );
    }
    let (farm, merchant) = (companies[0], companies[1]);
    let s = session.as_str();

    let (status, _, body) = world
        .send(
            "POST",
            "/integration-keys",
            Some(s),
            Some(farm),
            Some(json!({ "name": "Balança", "permissions": ["partner:read", "ticket:create"] })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "permission_not_for_company_kind");
    assert_eq!(
        body["error"]["message"],
        "Esta permissão não se aplica a este tipo de empresa."
    );

    let key = id_of(
        &ok(
            &world,
            "POST",
            "/integration-keys",
            s,
            farm,
            Some(json!({ "name": "Leitura", "permissions": ["partner:read"] })),
        )
        .await["data"]["id"],
    );
    let (status, _, body) = world
        .send(
            "PATCH",
            &format!("/integration-keys/{key}"),
            Some(s),
            Some(farm),
            Some(json!({ "permissions": ["partner:read", "scale:read"] })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "permission_not_for_company_kind");

    ok(
        &world,
        "POST",
        "/integration-keys",
        s,
        merchant,
        Some(json!({ "name": "Balança", "permissions": ["partner:read", "ticket:create"] })),
    )
    .await;
}

async fn qa_get(
    world: &World,
    uri: &str,
    bearer: Option<&str>,
    session: Option<&str>,
    company: Option<Uuid>,
) -> (StatusCode, Option<String>, Value) {
    let mut request = Request::builder()
        .method("GET")
        .uri(uri)
        .header("x-forwarded-for", "203.0.113.10")
        .header("user-agent", "journeys")
        .header("origin", ORIGIN);
    if let Some(key) = bearer {
        request = request.header("authorization", format!("Bearer {key}"));
    }
    if let Some(token) = session {
        request = request.header("cookie", format!("session={token}"));
    }
    if let Some(id) = company {
        request = request.header("x-company-id", id.to_string());
    }
    let response = world
        .app
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let cache = response
        .headers()
        .get("cache-control")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        cache,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_dashboard_summaries_follow_the_company_kind_and_the_key_permissions(pool: PgPool) {
    let world = world(pool).await;
    let (_, session) = world
        .sign_up(
            "Ana Souza",
            "ana@example.com",
            "+5514999990001",
            "529.982.247-25",
        )
        .await;
    let s = session.as_str();
    let mut companies = Vec::new();
    for (name, document, kind) in [
        ("Fazenda Boa Vista", "11.222.333/0001-81", "farm"),
        ("Cerealista Vale", "11.444.777/0001-61", "grain_merchant"),
    ] {
        let (status, _, body) = world
            .send(
                "POST",
                "/companies",
                Some(s),
                None,
                Some(json!({ "name": name, "document": document, "kind": kind })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        companies.push(
            body["data"]["id"]
                .as_str()
                .unwrap()
                .parse::<Uuid>()
                .unwrap(),
        );
    }
    let (farm, merchant) = (companies[0], companies[1]);
    let soy = ok(
        &world,
        "POST",
        "/products",
        s,
        merchant,
        Some(json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" })),
    )
    .await;
    let soy_id = id_of(&soy["data"]["id"]);

    let (status, _, body) = qa_get(&world, "/tickets/summary", None, Some(s), Some(farm)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"]["code"], "not_found");
    let (status, cache, body) =
        qa_get(&world, "/stock-balances/summary", None, Some(s), Some(farm)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(body["data"]["products"], json!([]));

    for uri in ["/tickets/summary", "/stock-balances/summary"] {
        let (status, cache, body) = qa_get(&world, uri, None, Some(s), Some(merchant)).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        assert_eq!(cache.as_deref(), Some("no-store"), "{uri}");
        let as_of = body["data"]["as_of"].as_str().unwrap();
        assert!(as_of.ends_with("-03:00"), "{uri}: {as_of}");
        assert!(!as_of.contains('.'), "{uri}: {as_of}");
    }
    let (_, _, body) = qa_get(
        &world,
        "/stock-balances/summary",
        None,
        Some(s),
        Some(merchant),
    )
    .await;
    assert_eq!(
        body["data"]["products"],
        json!([{ "product_id": soy_id, "product_name": "Soja", "total": 0, "own": 0, "partners": 0, "partners_owing": 0 }])
    );

    let reader = ok(
        &world,
        "POST",
        "/integration-keys",
        s,
        merchant,
        Some(json!({ "name": "Painel", "permissions": ["ticket:read", "stock_balance:read"] })),
    )
    .await["key"]
        .as_str()
        .unwrap()
        .to_string();
    let stock_only = ok(
        &world,
        "POST",
        "/integration-keys",
        s,
        merchant,
        Some(json!({ "name": "Estoque", "permissions": ["stock_balance:read"] })),
    )
    .await["key"]
        .as_str()
        .unwrap()
        .to_string();
    let farm_key = ok(
        &world,
        "POST",
        "/integration-keys",
        s,
        farm,
        Some(json!({ "name": "Fazenda", "permissions": ["stock_balance:read"] })),
    )
    .await["key"]
        .as_str()
        .unwrap()
        .to_string();

    for uri in ["/tickets/summary", "/stock-balances/summary"] {
        let (status, cache, body) = qa_get(&world, uri, Some(&reader), None, None).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        assert_eq!(cache.as_deref(), Some("no-store"), "{uri}");
    }
    let (status, _, body) = qa_get(&world, "/tickets/summary", Some(&stock_only), None, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, _, body) = qa_get(&world, "/tickets/summary", Some(&farm_key), None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, _, body) = qa_get(
        &world,
        "/stock-balances/summary",
        Some(&farm_key),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["products"], json!([]));

    let (status, _, body) = qa_get(
        &world,
        "/stock-balances/totals",
        Some(&stock_only),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "invalid");
    assert_eq!(body["error"]["field"], "product_id");
    let (status, _, body) = qa_get(
        &world,
        &format!(
            "/stock-balances/totals?product_id={soy_id}&own_stock=true&owner_id={}",
            Uuid::now_v7()
        ),
        Some(&stock_only),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["field"], "own_stock");
    let (status, _, body) = qa_get(
        &world,
        &format!("/stock-balances/totals?product_id={soy_id}"),
        Some(&stock_only),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["data"],
        json!({ "product_id": soy_id, "quantity": 0, "value": 0, "count": 0 })
    );
    let (status, _, body) = qa_get(
        &world,
        &format!("/stock-balances/totals?product_id={soy_id}"),
        Some(&farm_key),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["count"], 0);
    let (status, _, body) = qa_get(
        &world,
        "/stock-balances/totals?product_id=not-a-uuid",
        Some(&stock_only),
        None,
        None,
    )
    .await;
    assert!(status.is_client_error(), "{status} {body}");

    let restricted = qa_get(
        &world,
        "/stock-balances/summary",
        None,
        None,
        Some(merchant),
    )
    .await;
    assert!(restricted.0.is_client_error(), "{restricted:?}");
}

async fn qa_company(world: &World, session: &str, name: &str, document: &str, kind: &str) -> Uuid {
    let (status, _, body) = world
        .send(
            "POST",
            "/companies",
            Some(session),
            None,
            Some(json!({ "name": name, "document": document, "kind": kind })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["data"]["id"].as_str().unwrap().parse().unwrap()
}

async fn qa_join(world: &World, company: Uuid, user: Uuid) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.members (id, company_id, user_id, role, created_at) \
         VALUES ($1, $2, $3, 'restricted', now())",
    )
    .bind(id)
    .bind(company)
    .bind(user)
    .execute(&world.pool)
    .await
    .unwrap();
    id
}

fn qa_layout(title: &str) -> Value {
    json!({
        "schema_version": 1,
        "cards": [{
            "id": Uuid::now_v7(),
            "type": "number",
            "title": title,
            "x": 0,
            "y": 0,
            "w": 3,
            "h": 2,
            "metrics": [{ "metric": "finance.titles.overdue" }],
        }],
    })
}

async fn qa_save(
    world: &World,
    session: &str,
    company: Uuid,
    title: &str,
    version: Option<i64>,
) -> Value {
    let (status, _, body) = world
        .send(
            "PUT",
            "/dashboard",
            Some(session),
            Some(company),
            Some(json!({ "layout": qa_layout(title), "version": version })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["source"], "member");
    body["data"].clone()
}

async fn qa_layout_companies(world: &World, user: Uuid) -> Vec<Uuid> {
    sqlx::query_scalar(
        "SELECT company_id FROM dashboard.member_layouts WHERE user_id = $1 ORDER BY company_id",
    )
    .bind(user)
    .fetch_all(&world.pool)
    .await
    .unwrap()
}

fn qa_sorted(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort();
    ids
}

async fn qa_member_removed_counts(world: &World, user: Uuid) -> Vec<(Uuid, i64)> {
    sqlx::query_as(
        "SELECT company_id, (after->>'deleted_layouts')::BIGINT FROM audit.change_records \
         WHERE action = 'dashboard.member_removed' AND entity_id = $1 ORDER BY occurred_at, id",
    )
    .bind(user)
    .fetch_all(&world.pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_a_member_saves_and_reads_only_their_own_dashboard_in_the_active_company(pool: PgPool) {
    let world = world(pool).await;
    let (ana, ana_session) = world
        .sign_up(
            "Ana Souza",
            "ana@example.com",
            "+5514999990001",
            "529.982.247-25",
        )
        .await;
    let (bruno, bruno_session) = world
        .sign_up(
            "Bruno Lima",
            "bruno@example.com",
            "+5514999990002",
            "111.444.777-35",
        )
        .await;
    let (a, b) = (ana_session.as_str(), bruno_session.as_str());
    let farm = qa_company(&world, a, "Fazenda Boa Vista", "11.222.333/0001-81", "farm").await;
    let merchant = qa_company(
        &world,
        a,
        "Cerealista Vale",
        "11.444.777/0001-61",
        "grain_merchant",
    )
    .await;
    qa_join(&world, merchant, bruno).await;

    let (status, cache, body) = qa_get(&world, "/dashboard", None, Some(a), Some(merchant)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(
        body["data"],
        json!({ "source": "none", "layout": null, "version": null, "updated_at": null })
    );

    let saved = qa_save(&world, a, merchant, "Caixa da Ana", None).await;
    assert_eq!(saved["version"], 1);
    assert!(
        saved["updated_at"].as_str().unwrap().ends_with("-03:00"),
        "{saved}"
    );
    let (status, cache, body) = qa_get(&world, "/dashboard", None, Some(a), Some(merchant)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(body["data"], saved);
    assert_eq!(body["data"]["layout"]["cards"][0]["title"], "Caixa da Ana");

    let (status, _, body) = world
        .send(
            "PUT",
            "/dashboard",
            Some(a),
            Some(merchant),
            Some(json!({ "layout": qa_layout("Outra janela"), "version": null })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "dashboard_changed");

    let (_, _, body) = qa_get(&world, "/dashboard", None, Some(a), Some(farm)).await;
    assert_eq!(body["data"]["source"], "none", "{body}");
    let (_, _, body) = qa_get(&world, "/dashboard", None, Some(b), Some(merchant)).await;
    assert_eq!(body["data"]["source"], "none", "{body}");
    let (status, _, body) = qa_get(&world, "/dashboard", None, Some(b), Some(farm)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    let (status, _, body) =
        qa_get(&world, "/dashboard/default", None, Some(b), Some(merchant)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    for (method, payload) in [
        (
            "PUT",
            Some(json!({ "layout": qa_layout("Padrão"), "version": null })),
        ),
        ("DELETE", None),
    ] {
        let (status, _, body) = world
            .send(
                method,
                "/dashboard/default",
                Some(b),
                Some(merchant),
                payload,
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method}: {body}");
    }

    let default = ok(
        &world,
        "PUT",
        "/dashboard/default",
        a,
        merchant,
        Some(json!({ "layout": qa_layout("Padrão da empresa"), "version": null })),
    )
    .await;
    assert_eq!(default["data"]["version"], 1, "{default}");
    let (_, _, body) = qa_get(&world, "/dashboard", None, Some(b), Some(merchant)).await;
    assert_eq!(body["data"]["source"], "company", "{body}");
    assert_eq!(
        body["data"]["layout"]["cards"][0]["title"],
        "Padrão da empresa"
    );
    let (_, _, body) = qa_get(&world, "/dashboard/default", None, Some(a), Some(farm)).await;
    assert_eq!(body["data"]["source"], "none", "{body}");
    let (_, _, body) = qa_get(&world, "/dashboard", None, Some(a), Some(merchant)).await;
    assert_eq!(body["data"]["source"], "member", "{body}");

    let key = ok(
        &world,
        "POST",
        "/integration-keys",
        a,
        merchant,
        Some(json!({ "name": "Painel", "permissions": ["partner:read"] })),
    )
    .await["key"]
        .as_str()
        .unwrap()
        .to_string();
    for uri in ["/dashboard", "/dashboard/default", "/me/membership"] {
        let (status, _, body) = qa_get(&world, uri, Some(&key), None, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}: {body}");
    }

    let reset = ok(&world, "DELETE", "/dashboard", a, merchant, None).await;
    assert_eq!(reset["data"]["source"], "company", "{reset}");
    qa_save(&world, b, merchant, "Caixa do Bruno", None).await;
    assert_eq!(qa_layout_companies(&world, ana).await, Vec::<Uuid>::new());
    assert_eq!(qa_layout_companies(&world, bruno).await, vec![merchant]);

    world.drain().await;
    let mut actions: Vec<(String, Vec<Uuid>)> = sqlx::query_as(
        "SELECT action, subject_ids FROM audit.change_records WHERE action LIKE 'dashboard.%'",
    )
    .fetch_all(&world.pool)
    .await
    .unwrap();
    actions.sort();
    assert_eq!(
        actions,
        vec![
            ("dashboard.company_layout.save".to_string(), vec![]),
            ("dashboard.layout.reset".to_string(), vec![ana]),
            ("dashboard.layout.save".to_string(), vec![ana]),
            ("dashboard.layout.save".to_string(), vec![bruno]),
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_a_removed_left_or_purged_member_loses_only_that_company_dashboard(pool: PgPool) {
    let world = world(pool).await;
    let (ana, ana_session) = world
        .sign_up(
            "Ana Souza",
            "ana@example.com",
            "+5514999990001",
            "529.982.247-25",
        )
        .await;
    let (bruno, bruno_session) = world
        .sign_up(
            "Bruno Lima",
            "bruno@example.com",
            "+5514999990002",
            "111.444.777-35",
        )
        .await;
    let (carla, carla_session) = world
        .sign_up(
            "Carla Dias",
            "carla@example.com",
            "+5514999990003",
            "123.456.789-09",
        )
        .await;
    let (a, b, c) = (
        ana_session.as_str(),
        bruno_session.as_str(),
        carla_session.as_str(),
    );
    let farm = qa_company(&world, a, "Fazenda Boa Vista", "11.222.333/0001-81", "farm").await;
    let merchant = qa_company(
        &world,
        a,
        "Cerealista Vale",
        "11.444.777/0001-61",
        "grain_merchant",
    )
    .await;
    let bruno_farm = qa_join(&world, farm, bruno).await;
    let bruno_merchant = qa_join(&world, merchant, bruno).await;
    let carla_merchant = qa_join(&world, merchant, carla).await;
    for (session, company) in [(a, merchant), (b, farm), (b, merchant), (c, merchant)] {
        qa_save(&world, session, company, "Meu painel", None).await;
    }

    ok(
        &world,
        "DELETE",
        &format!("/members/{bruno_merchant}"),
        a,
        merchant,
        None,
    )
    .await;
    world.drain().await;
    assert_eq!(qa_layout_companies(&world, bruno).await, vec![farm]);
    assert_eq!(qa_layout_companies(&world, carla).await, vec![merchant]);
    assert_eq!(qa_layout_companies(&world, ana).await, vec![merchant]);
    let (status, _, body) = qa_get(&world, "/dashboard", None, Some(b), Some(merchant)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    ok(
        &world,
        "DELETE",
        &format!("/members/{carla_merchant}"),
        c,
        merchant,
        None,
    )
    .await;
    world.drain().await;
    assert_eq!(qa_layout_companies(&world, carla).await, Vec::<Uuid>::new());
    assert_eq!(qa_layout_companies(&world, ana).await, vec![merchant]);

    ok(
        &world,
        "DELETE",
        &format!("/members/{bruno_farm}"),
        a,
        farm,
        None,
    )
    .await;
    let readmitted = qa_join(&world, farm, bruno).await;
    let kept = qa_save(&world, b, farm, "Depois da volta", Some(1)).await;
    assert_eq!(kept["version"], 2);
    world.drain().await;
    assert_eq!(qa_layout_companies(&world, bruno).await, vec![farm]);
    let (_, _, body) = qa_get(&world, "/dashboard", None, Some(b), Some(farm)).await;
    assert_eq!(body["data"], kept);

    let pending_before: i64 =
        sqlx::query_scalar("SELECT count(*) FROM outbox.events WHERE event_type = 'MemberRemoved'")
            .fetch_one(&world.pool)
            .await
            .unwrap();
    ok(
        &world,
        "POST",
        &format!("/members/{bruno_farm}/purge"),
        a,
        farm,
        None,
    )
    .await;
    let published: i64 =
        sqlx::query_scalar("SELECT count(*) FROM outbox.events WHERE event_type = 'MemberRemoved'")
            .fetch_one(&world.pool)
            .await
            .unwrap();
    assert_eq!((pending_before, published), (0, 0));
    world.drain().await;
    let (_, _, body) = qa_get(&world, "/dashboard", None, Some(b), Some(farm)).await;
    assert_eq!(body["data"], kept);
    let purged: i64 = sqlx::query_scalar("SELECT count(*) FROM party.members WHERE id = $1")
        .bind(bruno_farm)
        .fetch_one(&world.pool)
        .await
        .unwrap();
    assert_eq!(purged, 0);

    ok(
        &world,
        "POST",
        &format!("/members/{readmitted}/purge"),
        a,
        farm,
        None,
    )
    .await;
    world.drain().await;
    assert_eq!(qa_layout_companies(&world, bruno).await, Vec::<Uuid>::new());
    assert_eq!(qa_layout_companies(&world, ana).await, vec![merchant]);

    assert_eq!(
        qa_member_removed_counts(&world, bruno).await,
        vec![(merchant, 1), (farm, 0), (farm, 1)]
    );
    assert_eq!(
        qa_member_removed_counts(&world, carla).await,
        vec![(merchant, 1)]
    );
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_deleting_the_account_and_purging_the_user_delete_their_dashboards(pool: PgPool) {
    let world = world(pool).await;
    let (ana, ana_session) = world
        .sign_up(
            "Ana Souza",
            "ana@example.com",
            "+5514999990001",
            "529.982.247-25",
        )
        .await;
    let (bruno, bruno_session) = world
        .sign_up(
            "Bruno Lima",
            "bruno@example.com",
            "+5514999990002",
            "111.444.777-35",
        )
        .await;
    let (a, b) = (ana_session.as_str(), bruno_session.as_str());
    let farm = qa_company(&world, a, "Fazenda Boa Vista", "11.222.333/0001-81", "farm").await;
    let merchant = qa_company(
        &world,
        a,
        "Cerealista Vale",
        "11.444.777/0001-61",
        "grain_merchant",
    )
    .await;
    qa_join(&world, farm, bruno).await;
    qa_join(&world, merchant, bruno).await;
    for (session, company) in [(a, farm), (a, merchant), (b, farm), (b, merchant)] {
        qa_save(&world, session, company, "Meu painel", None).await;
    }
    let both = qa_sorted(vec![farm, merchant]);

    let (status, _, body) = world
        .send(
            "POST",
            "/me/purge",
            Some(b),
            None,
            Some(json!({ "channel": "whatsapp" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let purge_request_id = body["data"]["id"].clone();
    world.drain().await;
    let code = world.code_for("+5514999990002");
    let (status, _, body) = world
        .send(
            "POST",
            "/auth/user-purge-confirmations",
            Some(b),
            None,
            Some(json!({ "purge_request_id": purge_request_id, "code": code })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    world.drain().await;

    let (status, _, body) = world.send("DELETE", "/me", Some(b), None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    world.drain().await;
    assert_eq!(qa_layout_companies(&world, bruno).await, Vec::<Uuid>::new());
    assert_eq!(qa_layout_companies(&world, ana).await, both);
    let mut removed = qa_member_removed_counts(&world, bruno).await;
    removed.sort();
    let mut expected = vec![(farm, 1), (merchant, 1)];
    expected.sort();
    assert_eq!(removed, expected);

    for company in [farm, merchant] {
        sqlx::query(
            "INSERT INTO dashboard.member_layouts (company_id, user_id, id, layout, version, created_at, updated_at) \
             VALUES ($1, $2, $3, '{\"schema_version\": 1, \"cards\": []}', 1, now(), now())",
        )
        .bind(company)
        .bind(bruno)
        .bind(Uuid::now_v7())
        .execute(&world.pool)
        .await
        .unwrap();
    }
    assert_eq!(qa_layout_companies(&world, bruno).await, both);

    sqlx::query("UPDATE party.user_purge_requests SET purge_at = now() - interval '1 minute'")
        .execute(&world.pool)
        .await
        .unwrap();
    let started =
        party::start_scheduled_user_purges_usecase(world.pool.clone(), crate::permission_catalog())
            .handle(
                &shared_kernel::Caller::system(None),
                party::StartScheduledUserPurgesRequest,
            )
            .await
            .unwrap();
    assert_eq!(started.purged, 1);
    world.drain().await;

    assert_eq!(qa_layout_companies(&world, bruno).await, Vec::<Uuid>::new());
    assert_eq!(qa_layout_companies(&world, ana).await, both);
    let inboxed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM dashboard.inbox WHERE subscriber = 'dashboard.UserPurged'",
    )
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(inboxed, 1);
}
