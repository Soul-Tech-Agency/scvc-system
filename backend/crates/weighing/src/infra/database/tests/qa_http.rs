use std::collections::BTreeSet;

use axum::Router;
use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::Next;
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::{link, outbox_types, saved_scale};
use crate::application::ports::fakes::FakePorts;

fn api(pool: &PgPool, actor: Actor) -> Router {
    let ports = FakePorts::new();
    crate::infra::http::router(
        pool.clone(),
        ports.clone(),
        ports.clone(),
        ports.clone(),
        ports,
    )
    .layer(axum::middleware::from_fn(
        move |mut request: Request, next: Next| {
            let actor = actor.clone();
            async move {
                request.extensions_mut().insert(actor.caller().clone());
                request.extensions_mut().insert(actor);
                next.run(request).await
            }
        },
    ))
}

fn key(company_id: Uuid, permissions: &[&str]) -> Actor {
    Actor::integration(
        None,
        Uuid::now_v7(),
        company_id,
        permissions
            .iter()
            .map(|p| p.to_string())
            .collect::<BTreeSet<_>>(),
    )
}

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let request = axum::http::Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn ticket(scale_id: Uuid) -> Value {
    json!({
        "scale_id": scale_id,
        "external_id": "1001",
        "scale_code": "A-1001",
        "direction": "inbound",
        "tare_weight_kg": 15000,
        "gross_weight_kg": 48000,
        "first_weighing_at": "2026-10-13T14:20:00-03:00",
        "second_weighing_at": "2026-10-13T15:05:00-03:00",
        "tractor_plate": "ABC1D23",
        "trailer_plates": ["XYZ9K87"],
        "product": { "external_id": "12", "name": "MILHO" },
        "participants": [ { "partner_type": "producer", "external_id": "15", "name": "MARCO" } ],
        "discounts": [ { "external_id": "1", "name": "UMIDADE", "measured_value": "18.0", "discount_percentage": "4.5", "weight_kg": 1485 } ],
        "third_party": false
    })
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_scale_key_imports_once_and_a_resend_answers_200_with_the_same_ticket(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let scale = saved_scale(&pool, company_id).await;
    let app = api(&pool, key(company_id, &["ticket:create"]));

    let (created, first) = send(&app, "POST", "/tickets", Some(ticket(scale.id()))).await;
    assert_eq!(created, StatusCode::CREATED, "{first}");
    assert!(first["data"].get("sent_fingerprint").is_none());
    assert_eq!(first["data"]["net_weight_kg"], 33000);
    assert_eq!(first["data"]["final_weight_kg"], 31515);

    let mut same = ticket(scale.id());
    same["tractor_plate"] = json!("abc-1d23");
    same["first_weighing_at"] = json!("2026-10-13T17:20:00.400Z");
    same["discounts"][0]["measured_value"] = json!("18");
    same["discounts"][0]["discount_percentage"] = json!("4.50");
    same["product"]["name"] = json!("  MILHO ");
    same.as_object_mut().unwrap().remove("third_party");
    let (status, again) = send(&app, "POST", "/tickets", Some(same)).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["data"]["id"], first["data"]["id"]);

    let mut changed = ticket(scale.id());
    changed["gross_weight_kg"] = json!(48001);
    let (status, conflict) = send(&app, "POST", "/tickets", Some(changed)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["error"]["code"], "ticket_conflict");

    let mut renamed = ticket(scale.id());
    renamed["participants"][0]["name"] = json!("MARCO ANTONIO");
    let (status, _) = send(&app, "POST", "/tickets", Some(renamed)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let alias_name: String = sqlx::query_scalar(
        "SELECT name FROM weighing.participant_aliases WHERE scale_id = $1 AND external_id = '15'",
    )
    .bind(scale.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(alias_name, "MARCO");
    let tickets: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.tickets")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(tickets, 1);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_scale_key_surface_is_only_what_its_permissions_allow(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let scale = saved_scale(&pool, company_id).await;
    let app = api(&pool, key(company_id, &["ticket:create"]));

    let mut unknown = ticket(scale.id());
    unknown["weight_tons"] = json!(33);
    let (status, _) = send(&app, "POST", "/tickets", Some(unknown)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let mut bad_decimal = ticket(scale.id());
    bad_decimal["discounts"][0]["measured_value"] = json!(18.0);
    let (status, _) = send(&app, "POST", "/tickets", Some(bad_decimal)).await;
    assert!(status.is_client_error(), "{status}");

    let mut minimal = ticket(scale.id());
    for field in [
        "tractor_plate",
        "trailer_plates",
        "product",
        "participants",
        "discounts",
        "third_party",
    ] {
        minimal.as_object_mut().unwrap().remove(field);
    }
    minimal["external_id"] = json!("1002");
    let (status, body) = send(&app, "POST", "/tickets", Some(minimal)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["stock_status"], "skipped");
    let id = body["data"]["id"].as_str().unwrap().to_string();

    for (method, uri) in [
        ("GET", "/tickets".to_string()),
        ("GET", format!("/tickets/{id}")),
        ("POST", format!("/tickets/{id}/revert")),
        ("POST", format!("/tickets/{id}/purge")),
        ("DELETE", format!("/tickets/{id}")),
        ("GET", "/scales".to_string()),
        ("GET", "/participant-aliases".to_string()),
    ] {
        let (status, body) = send(&app, method, &uri, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}: {body}");
    }
    let (status, _) = send(
        &app,
        "POST",
        &format!("/tickets/{id}/repost"),
        Some(json!({ "harvest_id": null })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let other_company = Uuid::now_v7();
    let foreign = api(&pool, key(other_company, &["ticket:create", "ticket:read"]));
    let (status, _) = send(&foreign, "POST", "/tickets", Some(ticket(scale.id()))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(&foreign, "GET", &format!("/tickets/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let without = api(&pool, key(company_id, &["ticket:read"]));
    let (status, _) = send(&without, "POST", "/tickets", Some(ticket(scale.id()))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_created_ticket_shows_its_decimals_as_every_read_does(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let scale = saved_scale(&pool, company_id).await;
    let app = api(&pool, key(company_id, &["ticket:create", "ticket:read"]));

    let (_, created) = send(&app, "POST", "/tickets", Some(ticket(scale.id()))).await;
    let id = created["data"]["id"].as_str().unwrap().to_string();
    let (_, read) = send(&app, "GET", &format!("/tickets/{id}"), None).await;

    assert_eq!(read["data"]["discounts"][0]["measured_value"], "18.000");
    assert_eq!(read["data"]["discounts"][0]["discount_percentage"], "4.500");
    assert_eq!(created["data"]["discounts"], read["data"]["discounts"]);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_import_size_limits_answer_422_with_the_field(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let scale = saved_scale(&pool, company_id).await;
    let app = api(&pool, key(company_id, &["ticket:create"]));
    let long = |n: usize| "x".repeat(n);

    let mut at_limit = ticket(scale.id());
    at_limit["external_id"] = json!(format!("  {}  ", long(64)));
    at_limit["participants"][0]["name"] = json!(long(200));
    at_limit["trailer_plates"] = json!(["A1", "A2", "A3", "A4", "A5"]);
    let (status, body) = send(&app, "POST", "/tickets", Some(at_limit)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let cases = [
        ("external_id", json!(long(65)), "external_id"),
        ("scale_code", json!(long(65)), "scale_code"),
        (
            "trailer_plates",
            json!(["A1", "A2", "A3", "A4", "A5", "A6"]),
            "trailer_plates",
        ),
    ];
    for (key_name, value, field) in cases {
        let mut over = ticket(scale.id());
        over["external_id"] = json!(format!("over-{key_name}"));
        over[key_name] = value;
        let (status, body) = send(&app, "POST", "/tickets", Some(over)).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{key_name}: {body}"
        );
        assert_eq!(body["error"]["code"], "invalid");
        assert_eq!(body["error"]["field"], field, "{body}");
    }

    let mut long_name = ticket(scale.id());
    long_name["external_id"] = json!("over-name");
    long_name["participants"][0]["name"] = json!(long(201));
    let (status, body) = send(&app, "POST", "/tickets", Some(long_name)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["field"], "participants.0.name");

    let tickets: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.tickets")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(tickets, 1);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_third_party_ticket_is_imported_skipped_even_with_its_links_complete(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let scale = saved_scale(&pool, company_id).await;
    let app = api(&pool, key(company_id, &["ticket:create"]));
    let (status, _) = send(&app, "POST", "/tickets", Some(ticket(scale.id()))).await;
    assert_eq!(status, StatusCode::CREATED);
    link(
        &pool,
        scale.id(),
        Some(Uuid::now_v7()),
        Some(Uuid::now_v7()),
        false,
    )
    .await;
    let mut avulsa = ticket(scale.id());
    avulsa["external_id"] = json!("1002");
    avulsa["third_party"] = json!(true);

    let (status, created) = send(&app, "POST", "/tickets", Some(avulsa.clone())).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["data"]["third_party"], true);
    assert_eq!(created["data"]["stock_status"], "skipped");
    let (status, again) = send(&app, "POST", "/tickets", Some(avulsa.clone())).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["data"]["id"], created["data"]["id"]);
    avulsa.as_object_mut().unwrap().remove("third_party");
    let (status, conflict) = send(&app, "POST", "/tickets", Some(avulsa)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["error"]["code"], "ticket_conflict");

    let stored: (bool, String) = sqlx::query_as(
        "SELECT t.third_party, s.stock_status FROM weighing.tickets t \
         JOIN weighing.ticket_stock s ON s.ticket_id = t.id WHERE t.external_id = '1002'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, (true, "skipped".to_string()));
    assert!(
        !outbox_types(&pool)
            .await
            .iter()
            .any(|t| t == "TicketStockRequested")
    );
}

async fn send_raw(app: &Router, uri: &str) -> (StatusCode, Option<String>, Value) {
    let request = axum::http::Request::builder()
        .method("GET")
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let cache = response
        .headers()
        .get(axum::http::header::CACHE_CONTROL)
        .map(|v| v.to_str().unwrap().to_string());
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        cache,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_summary_route_answers_todays_totals_with_no_store(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let scale = saved_scale(&pool, company_id).await;
    let importer = api(&pool, key(company_id, &["ticket:create"]));
    let now = chrono::Utc::now();
    let today = crate::enterprise::value_objects::brasilia::date_of(now);
    let start = crate::enterprise::value_objects::brasilia::start_of(today);
    let mut today_ticket = ticket(scale.id());
    today_ticket["first_weighing_at"] = json!(start);
    today_ticket["second_weighing_at"] = json!(start);
    let (created, body) = send(&importer, "POST", "/tickets", Some(today_ticket)).await;
    assert_eq!(created, StatusCode::CREATED, "{body}");
    let mut old_ticket = ticket(scale.id());
    old_ticket["external_id"] = json!("1002");
    let (created, body) = send(&importer, "POST", "/tickets", Some(old_ticket)).await;
    assert_eq!(created, StatusCode::CREATED, "{body}");

    let reader = api(&pool, key(company_id, &["ticket:read"]));
    let (status, cache, body) = send_raw(&reader, "/tickets/summary").await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    let data = &body["data"];
    assert_eq!(data["date"], json!(today.to_string()));
    assert!(data["as_of"].as_str().unwrap().ends_with("-03:00"));
    assert_eq!(
        data["inbound"],
        json!({ "count": 1, "net_weight_kg": 33000 })
    );
    assert_eq!(data["outbound"], json!({ "count": 0, "net_weight_kg": 0 }));
    assert_eq!(data["third_party"], json!({ "count": 0 }));
    assert_eq!(
        data["by_product"],
        json!([{
            "product_id": null,
            "product_name": null,
            "inbound": { "count": 1, "net_weight_kg": 33000 },
            "outbound": { "count": 0, "net_weight_kg": 0 }
        }])
    );
    assert_eq!(
        data["needs_attention"],
        json!({ "awaiting_links": 2, "rejected": 0 })
    );
    assert!(!body.to_string().contains("MARCO"));
    assert!(!body.to_string().contains("ABC1D23"));

    let (status, _, body) =
        send_raw(&reader, "/tickets?stock_status=awaiting_links,rejected").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["meta"]["total"], 2);
    let (status, _, body) = send_raw(&reader, "/tickets?stock_status=awaiting_links,done").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["field"], "stock_status");

    let (status, _, _) = send_raw(&importer, "/tickets/summary").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = send(&reader, "POST", "/tickets/summary", None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    let other = api(&pool, key(Uuid::now_v7(), &["ticket:read"]));
    let (status, _, body) = send_raw(&other, "/tickets/summary").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["inbound"]["count"], 0);
    assert_eq!(body["data"]["needs_attention"]["awaiting_links"], 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_the_stock_status_list_takes_one_to_seven_values_and_refuses_the_rest(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let scale = saved_scale(&pool, company_id).await;
    let app = api(&pool, key(company_id, &["ticket:create", "ticket:read"]));
    let mut avulsa = ticket(scale.id());
    avulsa["external_id"] = json!("2001");
    avulsa["third_party"] = json!(true);
    for body in [ticket(scale.id()), avulsa] {
        let (status, created) = send(&app, "POST", "/tickets", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
    }
    let every = "skipped,awaiting_links,requested,posted,rejected,reversal_requested,reverted";

    let cases = [
        ("awaiting_links", 1),
        ("skipped", 1),
        ("awaiting_links,skipped", 2),
        ("rejected,rejected,awaiting_links", 1),
        (every, 2),
        ("posted,requested", 0),
    ];
    for (value, total) in cases {
        let (status, _, body) = send_raw(&app, &format!("/tickets?stock_status={value}")).await;
        assert_eq!(status, StatusCode::OK, "{value}: {body}");
        assert_eq!(body["meta"]["total"], total, "{value}: {body}");
    }
    let (_, _, body) = send_raw(&app, "/tickets?stock_status=awaiting_links%2Cskipped").await;
    assert_eq!(body["meta"]["total"], 2, "{body}");

    for value in [
        format!("{every},posted"),
        "".to_string(),
        "awaiting_links,".to_string(),
        "awaiting_links,pending".to_string(),
        "Rejected".to_string(),
    ] {
        let (status, _, body) = send_raw(&app, &format!("/tickets?stock_status={value}")).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{value:?}: {body}"
        );
        assert_eq!(body["error"]["code"], "invalid", "{value:?}: {body}");
        assert_eq!(body["error"]["field"], "stock_status", "{value:?}: {body}");
    }
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_the_summary_as_of_has_no_fraction_and_another_company_sees_nothing(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let scale = saved_scale(&pool, company_id).await;
    let importer = api(&pool, key(company_id, &["ticket:create"]));
    let now = chrono::Utc::now();
    let mut today = ticket(scale.id());
    today["first_weighing_at"] = json!(now - chrono::Duration::minutes(1));
    today["second_weighing_at"] = json!(now - chrono::Duration::seconds(1));
    let (status, body) = send(&importer, "POST", "/tickets", Some(today)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let reader = api(&pool, key(company_id, &["ticket:read"]));
    let (status, cache, body) = send_raw(&reader, "/tickets/summary").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    let as_of = body["data"]["as_of"].as_str().unwrap();
    assert_eq!(as_of.len(), "2026-11-23T14:05:12-03:00".len(), "{as_of}");
    assert!(as_of.ends_with("-03:00"), "{as_of}");
    let parsed = chrono::DateTime::parse_from_rfc3339(as_of).unwrap();
    assert!((chrono::Utc::now() - parsed.to_utc()).num_seconds().abs() < 60);
    assert_eq!(body["data"]["inbound"]["count"], 1, "{body}");

    let (status, cache, body) = send_raw(
        &api(&pool, key(Uuid::now_v7(), &["ticket:read"])),
        "/tickets/summary",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(
        body["data"]["inbound"],
        json!({ "count": 0, "net_weight_kg": 0 })
    );
    assert_eq!(body["data"]["by_product"], json!([]));
    assert_eq!(
        body["data"]["needs_attention"],
        json!({ "awaiting_links": 0, "rejected": 0 })
    );
}
