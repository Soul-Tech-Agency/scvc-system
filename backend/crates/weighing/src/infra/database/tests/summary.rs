use std::collections::BTreeSet;

use axum::Router;
use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use axum::middleware::Next;
use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::{register, saved_scale, tickets};
use crate::application::ports::fakes::FakePorts;
use crate::application::repositories::{NeedsAttention, TicketRepository, TicketTotals};
use crate::application::usecases::ticket::register::ProductInput;
use crate::application::usecases::ticket::register::RegisterTicketRequest;
use crate::application::usecases::ticket::register::tests::request;
use crate::enterprise::entities::Ticket;
use crate::enterprise::value_objects::Direction;
use crate::enterprise::value_objects::brasilia::{date_of, end_of, start_of};

fn weighed(
    scale_id: Uuid,
    external_id: &str,
    at: DateTime<Utc>,
    direction: &str,
    product: &str,
) -> RegisterTicketRequest {
    let mut request = request(scale_id, external_id);
    request.direction = direction.into();
    request.first_weighing_at = at - Duration::minutes(30);
    request.second_weighing_at = at;
    request.product = Some(ProductInput {
        external_id: product.into(),
        name: format!("PRODUTO {product}"),
    });
    request
}

async fn link_product(pool: &PgPool, scale_id: Uuid, external_id: &str, product_id: Uuid) {
    sqlx::query(
        "UPDATE weighing.product_aliases SET product_id = $3 WHERE scale_id = $1 AND external_id = $2",
    )
    .bind(scale_id)
    .bind(external_id)
    .bind(product_id)
    .execute(pool)
    .await
    .unwrap();
}

async fn set_rejected(pool: &PgPool, ticket: &Ticket) {
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'rejected', stock_rejection = 'harvest_not_found' WHERE ticket_id = $1",
    )
    .bind(ticket.id())
    .execute(pool)
    .await
    .unwrap();
}

async fn set_removed(pool: &PgPool, ticket: &Ticket) {
    sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
        .bind(ticket.id())
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn totals_today_tickets_per_direction_avulsa_and_linked_product(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await.id();
    let now = Utc::now();
    let soja = Uuid::now_v7();
    register(&pool, company, weighed(scale, "1", now, "inbound", "12")).await;
    link_product(&pool, scale, "12", soja).await;
    register(&pool, company, weighed(scale, "2", now, "inbound", "12")).await;
    register(&pool, company, weighed(scale, "3", now, "outbound", "12")).await;
    register(&pool, company, weighed(scale, "4", now, "inbound", "99")).await;
    let mut avulsa = weighed(scale, "5", now, "inbound", "12");
    avulsa.third_party = Some(true);
    register(&pool, company, avulsa).await;
    register(
        &pool,
        company,
        weighed(scale, "6", now - Duration::days(2), "inbound", "12"),
    )
    .await;
    let removed = register(&pool, company, weighed(scale, "7", now, "inbound", "12")).await;
    set_removed(&pool, &removed).await;
    let other = Uuid::now_v7();
    let other_scale = saved_scale(&pool, other).await.id();
    register(
        &pool,
        other,
        weighed(other_scale, "1", now, "inbound", "12"),
    )
    .await;
    let today = date_of(now);

    let mut totals = tickets(&pool)
        .totals_between(company, start_of(today), end_of(today))
        .await
        .unwrap();
    totals.sort_by_key(|t| (t.direction.as_str(), t.third_party, t.product_id));

    let mut expected = vec![
        TicketTotals {
            direction: Direction::Inbound,
            third_party: false,
            product_id: Some(soja),
            count: 2,
            net_weight_kg: 66_000,
        },
        TicketTotals {
            direction: Direction::Inbound,
            third_party: false,
            product_id: None,
            count: 1,
            net_weight_kg: 33_000,
        },
        TicketTotals {
            direction: Direction::Inbound,
            third_party: true,
            product_id: Some(soja),
            count: 1,
            net_weight_kg: 33_000,
        },
        TicketTotals {
            direction: Direction::Outbound,
            third_party: false,
            product_id: Some(soja),
            count: 1,
            net_weight_kg: 33_000,
        },
    ];
    expected.sort_by_key(|t| (t.direction.as_str(), t.third_party, t.product_id));
    assert_eq!(totals, expected);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn counts_tickets_awaiting_links_or_rejected_not_removed_of_the_company(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await.id();
    let old = Utc::now() - Duration::days(30);
    register(&pool, company, weighed(scale, "1", old, "inbound", "12")).await;
    register(
        &pool,
        company,
        weighed(scale, "2", Utc::now(), "outbound", "12"),
    )
    .await;
    let rejected = register(&pool, company, weighed(scale, "3", old, "inbound", "12")).await;
    set_rejected(&pool, &rejected).await;
    let removed = register(&pool, company, weighed(scale, "4", old, "inbound", "12")).await;
    set_rejected(&pool, &removed).await;
    set_removed(&pool, &removed).await;
    let mut avulsa = weighed(scale, "5", old, "inbound", "12");
    avulsa.third_party = Some(true);
    register(&pool, company, avulsa).await;
    let other = Uuid::now_v7();
    let other_scale = saved_scale(&pool, other).await.id();
    register(
        &pool,
        other,
        weighed(other_scale, "1", old, "inbound", "12"),
    )
    .await;

    let attention = tickets(&pool).needs_attention(company).await.unwrap();

    assert_eq!(
        attention,
        NeedsAttention {
            awaiting_links: 2,
            rejected: 1
        }
    );
}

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

async fn get(app: &Router, uri: &str) -> (StatusCode, Option<String>, Value) {
    let request = axum::http::Request::builder()
        .method("GET")
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let cache = response
        .headers()
        .get(CACHE_CONTROL)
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

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_summary_route_answers_totals_without_cache_and_checks_the_permission(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await.id();
    register(
        &pool,
        company,
        weighed(scale, "1", Utc::now(), "inbound", "12"),
    )
    .await;
    let rejected = register(
        &pool,
        company,
        weighed(scale, "2", Utc::now(), "outbound", "12"),
    )
    .await;
    set_rejected(&pool, &rejected).await;

    let (status, cache, body) = get(
        &api(&pool, key(company, &["ticket:read"])),
        "/tickets/summary",
    )
    .await;
    let (denied, _, _) = get(
        &api(&pool, key(company, &["scale:read"])),
        "/tickets/summary",
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    let data = &body["data"];
    assert_eq!(data["date"], json!(date_of(Utc::now()).to_string()));
    assert!(data["as_of"].as_str().unwrap().ends_with("-03:00"));
    assert_eq!(
        data["inbound"],
        json!({ "count": 1, "net_weight_kg": 33000 })
    );
    assert_eq!(
        data["outbound"],
        json!({ "count": 1, "net_weight_kg": 33000 })
    );
    assert_eq!(data["third_party"], json!({ "count": 0 }));
    assert_eq!(
        data["by_product"],
        json!([{
            "product_id": null,
            "product_name": null,
            "inbound": { "count": 1, "net_weight_kg": 33000 },
            "outbound": { "count": 1, "net_weight_kg": 33000 }
        }])
    );
    assert_eq!(
        data["needs_attention"],
        json!({ "awaiting_links": 1, "rejected": 1 })
    );
    assert_eq!(denied, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_list_takes_a_comma_separated_stock_status(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await.id();
    let awaiting = register(
        &pool,
        company,
        weighed(scale, "1", Utc::now(), "inbound", "12"),
    )
    .await;
    let rejected = register(
        &pool,
        company,
        weighed(scale, "2", Utc::now(), "inbound", "12"),
    )
    .await;
    set_rejected(&pool, &rejected).await;
    let mut avulsa = weighed(scale, "3", Utc::now(), "inbound", "12");
    avulsa.third_party = Some(true);
    register(&pool, company, avulsa).await;
    let app = api(&pool, key(company, &["ticket:read"]));

    let (both, _, both_body) = get(&app, "/tickets?stock_status=awaiting_links,rejected").await;
    let (single, _, single_body) = get(&app, "/tickets?stock_status=rejected").await;
    let (unknown, _, unknown_body) = get(&app, "/tickets?stock_status=rejected,done").await;

    assert_eq!(both, StatusCode::OK);
    let mut ids: Vec<String> = both_body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap().to_string())
        .collect();
    ids.sort();
    let mut expected = vec![awaiting.id().to_string(), rejected.id().to_string()];
    expected.sort();
    assert_eq!(ids, expected);
    assert_eq!(single, StatusCode::OK);
    assert_eq!(single_body["meta"]["total"], json!(1));
    assert_eq!(unknown, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(unknown_body["error"]["field"], json!("stock_status"));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_rejected_tickets_have_a_partial_index(pool: PgPool) {
    let definition: String = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes WHERE schemaname = 'weighing' AND indexname = 'ticket_stock_rejected_idx'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert!(definition.contains("(company_id, ticket_id)"));
    assert!(definition.contains("WHERE (stock_status = 'rejected'::text)"));
}
