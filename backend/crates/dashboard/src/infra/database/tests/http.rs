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

use super::outbox_actions;
use crate::application::document::tests::sample;

fn api(pool: &PgPool, actor: Actor) -> Router {
    crate::router(pool.clone()).layer(axum::middleware::from_fn(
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

fn person(company_id: Uuid, user_id: Uuid, owner: bool) -> Actor {
    Actor::user(None, user_id, company_id, owner, BTreeSet::new())
}

fn key(company_id: Uuid) -> Actor {
    Actor::integration(
        None,
        Uuid::now_v7(),
        company_id,
        ["stock_balance:read".to_string()].into_iter().collect(),
    )
}

async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<String>,
) -> (StatusCode, Option<String>, Value) {
    let request = axum::http::Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, Body::from))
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

fn body(layout: Value, version: Value) -> Option<String> {
    Some(json!({ "layout": layout, "version": version }).to_string())
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_member_saves_edits_conflicts_and_restores_the_default(pool: PgPool) {
    let (company, user) = (Uuid::now_v7(), Uuid::now_v7());
    let app = api(&pool, person(company, user, false));

    let (status, cache, empty) = send(&app, "GET", "/dashboard", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(
        empty["data"],
        json!({ "source": "none", "layout": null, "version": null, "updated_at": null })
    );

    let (status, cache, first) = send(&app, "PUT", "/dashboard", body(sample(), Value::Null)).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(first["data"]["source"], "member");
    assert_eq!(first["data"]["version"], 1);
    assert_eq!(first["data"]["layout"], sample());
    let updated_at = first["data"]["updated_at"].as_str().unwrap();
    assert!(updated_at.ends_with("-03:00"), "{updated_at}");
    assert!(!updated_at.contains('.'), "{updated_at}");

    let (status, _, second) = send(&app, "PUT", "/dashboard", body(sample(), json!(1))).await;
    assert_eq!(status, StatusCode::OK, "{second}");
    assert_eq!(second["data"]["version"], 2);

    let (status, _, stale) = send(&app, "PUT", "/dashboard", body(sample(), json!(1))).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(stale["error"]["code"], "dashboard_changed");
    assert_eq!(
        stale["error"]["message"],
        "Seu painel foi alterado em outra janela. Recarregue para ver a versão atual."
    );

    let mut bad = sample();
    bad["cards"][1]["w"] = json!(12);
    let (status, _, invalid) = send(&app, "PUT", "/dashboard", body(bad, json!(2))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(invalid["error"]["field"], "layout");
    assert_eq!(invalid["error"]["message"], "Painel inválido: card 2, w.");

    let (status, _, reset) = send(&app, "DELETE", "/dashboard", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reset["data"]["source"], "none");
    assert_eq!(
        outbox_actions(&pool).await,
        [
            "dashboard.layout.save",
            "dashboard.layout.save",
            "dashboard.layout.reset"
        ]
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_company_default_is_owner_only_and_reaches_members_without_their_own(pool: PgPool) {
    let company = Uuid::now_v7();
    let owner = api(&pool, person(company, Uuid::now_v7(), true));
    let restricted = api(&pool, person(company, Uuid::now_v7(), false));

    for (method, payload) in [
        ("GET", None),
        ("PUT", body(sample(), Value::Null)),
        ("DELETE", None),
    ] {
        let (status, _, _) = send(&restricted, method, "/dashboard/default", payload).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method}");
    }

    let (status, _, saved) = send(
        &owner,
        "PUT",
        "/dashboard/default",
        body(sample(), Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["source"], "company");

    let (_, _, seen) = send(&restricted, "GET", "/dashboard", None).await;
    assert_eq!(seen["data"]["source"], "company");
    assert_eq!(seen["data"]["layout"], sample());

    let other_company = api(&pool, person(Uuid::now_v7(), Uuid::now_v7(), false));
    let (_, _, elsewhere) = send(&other_company, "GET", "/dashboard", None).await;
    assert_eq!(elsewhere["data"]["source"], "none");

    let (status, cache, reset) = send(&owner, "DELETE", "/dashboard/default", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(reset["data"]["source"], "none");
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn an_integration_key_gets_403_on_every_dashboard_route(pool: PgPool) {
    let app = api(&pool, key(Uuid::now_v7()));

    for (method, uri) in [
        ("GET", "/dashboard"),
        ("PUT", "/dashboard"),
        ("DELETE", "/dashboard"),
        ("GET", "/dashboard/default"),
        ("PUT", "/dashboard/default"),
        ("DELETE", "/dashboard/default"),
    ] {
        let payload = (method == "PUT")
            .then(|| body(sample(), Value::Null))
            .flatten();
        let (status, _, _) = send(&app, method, uri, payload).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM dashboard.member_layouts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_body_over_64_kib_or_with_unknown_fields_is_refused(pool: PgPool) {
    let app = api(&pool, person(Uuid::now_v7(), Uuid::now_v7(), false));
    let mut big = sample();
    big["cards"][0]["title"] = json!("x".repeat(70 * 1024));

    let (status, _, refused) = send(&app, "PUT", "/dashboard", body(big, Value::Null)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(refused["error"]["code"], "bad_request");

    let extra = Some(json!({ "layout": sample(), "version": null, "owner": true }).to_string());
    let (status, _, _) = send(&app, "PUT", "/dashboard", extra).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _, _) = send(
        &app,
        "PUT",
        "/dashboard",
        Some(json!({ "version": null }).to_string()),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM dashboard.member_layouts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}
