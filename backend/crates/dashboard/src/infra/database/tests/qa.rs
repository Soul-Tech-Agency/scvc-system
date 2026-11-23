use std::collections::BTreeSet;

use axum::Router;
use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::Next;
use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use shared_kernel::events::{CompanyPurged, EventEnvelope, MemberRemoved, UserPurged};
use shared_kernel::{Actor, Caller};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::repository;
use crate::application::document::tests::sample;
use crate::application::repositories::LayoutRepository;
use crate::enterprise::value_objects::Scope;
use crate::infra::events::subscribers;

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

fn put(layout: Value, version: Value) -> Option<Value> {
    Some(json!({ "layout": layout, "version": version }))
}

async fn actions(pool: &PgPool) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT payload->'payload' FROM outbox.events WHERE event_type = 'ActionPerformed' ORDER BY created_at, id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn rows(pool: &PgPool) -> (i64, i64) {
    let members = sqlx::query_scalar("SELECT count(*) FROM dashboard.member_layouts")
        .fetch_one(pool)
        .await
        .unwrap();
    let companies = sqlx::query_scalar("SELECT count(*) FROM dashboard.company_layouts")
        .fetch_one(pool)
        .await
        .unwrap();
    (members, companies)
}

async fn deliver(pool: &PgPool, envelope: &EventEnvelope) {
    subscribers(pool.clone())
        .into_iter()
        .find(|s| s.event_type() == envelope.event_type)
        .unwrap()
        .handle(envelope)
        .await
        .unwrap();
}

fn small(title: &str) -> Value {
    json!({
        "schema_version": 1,
        "cards": [{ "id": Uuid::now_v7(), "type": "number", "title": title,
                    "x": 0, "y": 0, "w": 3, "h": 2, "metrics": [ { "metric": "stock.total" } ] }]
    })
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_each_change_is_audited_with_the_contract_fields_and_a_conflict_writes_nothing(
    pool: PgPool,
) {
    let (company, user, boss) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let member = api(&pool, person(company, user, false));
    let owner = api(&pool, person(company, boss, true));

    let (status, first) = send(&member, "PUT", "/dashboard", put(small("Um"), Value::Null)).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (status, second) = send(&member, "PUT", "/dashboard", put(small("Dois"), json!(1))).await;
    assert_eq!(status, StatusCode::OK, "{second}");
    let (status, stale) = send(&member, "PUT", "/dashboard", put(small("Três"), json!(1))).await;
    assert_eq!(status, StatusCode::CONFLICT, "{stale}");
    let (status, _) = send(&member, "DELETE", "/dashboard", None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(
        &owner,
        "PUT",
        "/dashboard/default",
        put(small("Padrão"), Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(&owner, "DELETE", "/dashboard/default", None).await;
    assert_eq!(status, StatusCode::OK);

    let records = actions(&pool).await;
    let summary: Vec<_> = records
        .iter()
        .map(|r| {
            (
                r["action"].as_str().unwrap().to_string(),
                r["entity"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("dashboard.layout.save".into(), "layout".into()),
            ("dashboard.layout.save".into(), "layout".into()),
            ("dashboard.layout.reset".into(), "layout".into()),
            (
                "dashboard.company_layout.save".into(),
                "company_layout".into()
            ),
            (
                "dashboard.company_layout.reset".into(),
                "company_layout".into()
            ),
        ]
    );
    let (save1, save2, reset, default_save, default_reset) = (
        &records[0],
        &records[1],
        &records[2],
        &records[3],
        &records[4],
    );
    assert_eq!(save1["entity_id"], save2["entity_id"]);
    assert_eq!(save1["entity_id"], reset["entity_id"]);
    assert_eq!(save1["before"], Value::Null);
    assert_eq!(save1["after"]["version"], 1);
    assert_eq!(save1["after"]["layout"]["cards"][0]["title"], "Um");
    assert_eq!(save2["before"]["version"], 1);
    assert_eq!(save2["before"]["layout"]["cards"][0]["title"], "Um");
    assert_eq!(save2["after"]["version"], 2);
    assert_eq!(save2["after"]["layout"]["cards"][0]["title"], "Dois");
    assert_eq!(reset["before"]["version"], 2);
    assert_eq!(reset["after"], Value::Null);
    for record in [save1, save2, reset] {
        assert_eq!(record["subject_ids"], json!([user]), "{record}");
        assert_eq!(record["company_id"], json!(company));
        assert_eq!(record["personal_fields"], json!([]));
        assert!(
            record["actor"].to_string().contains(&user.to_string()),
            "{record}"
        );
    }
    for record in [default_save, default_reset] {
        assert_eq!(record["subject_ids"], json!([]), "{record}");
        assert_eq!(record["personal_fields"], json!([]));
        assert!(
            record["actor"].to_string().contains(&boss.to_string()),
            "{record}"
        );
    }
    assert_eq!(default_save["entity_id"], default_reset["entity_id"]);
    assert_ne!(default_save["entity_id"], save1["entity_id"]);
    assert!(!records.iter().any(|r| r.to_string().contains("Três")));
    assert_eq!(rows(&pool).await, (0, 0));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_the_version_rule_covers_every_combination_and_the_fallback_to_the_default(
    pool: PgPool,
) {
    let (company, user, boss) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let member = api(&pool, person(company, user, false));
    let owner = api(&pool, person(company, boss, true));

    let (status, body) = send(&member, "PUT", "/dashboard", put(sample(), json!(1))).await;
    assert_eq!(status, StatusCode::CONFLICT, "no row, version 1: {body}");
    assert_eq!(body["error"]["code"], "dashboard_changed");
    let (status, body) = send(&owner, "PUT", "/dashboard/default", put(sample(), json!(1))).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "no default, version 1: {body}"
    );

    let (status, default) = send(
        &owner,
        "PUT",
        "/dashboard/default",
        put(small("Padrão"), Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{default}");
    let (_, seen) = send(&member, "GET", "/dashboard", None).await;
    assert_eq!(seen["data"]["source"], "company");
    assert_eq!(seen["data"]["version"], 1);

    let (status, body) = send(&member, "PUT", "/dashboard", put(small("Meu"), json!(1))).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "the company's version is not the member's: {body}"
    );
    let (status, own) = send(&member, "PUT", "/dashboard", put(small("Meu"), Value::Null)).await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert_eq!(own["data"]["source"], "member");
    assert_eq!(own["data"]["version"], 1);
    let (status, body) = send(
        &member,
        "PUT",
        "/dashboard",
        put(small("De novo"), Value::Null),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "a row exists for null: {body}"
    );
    let (status, body) = send(&member, "PUT", "/dashboard", put(small("Futuro"), json!(7))).await;
    assert_eq!(status, StatusCode::CONFLICT, "another version: {body}");

    let (_, mine) = send(&member, "GET", "/dashboard", None).await;
    assert_eq!(mine["data"]["layout"]["cards"][0]["title"], "Meu");
    let (_, unchanged) = send(&owner, "GET", "/dashboard/default", None).await;
    assert_eq!(unchanged["data"]["layout"]["cards"][0]["title"], "Padrão");
    assert_eq!(unchanged["data"]["version"], 1);

    let (status, back) = send(&member, "DELETE", "/dashboard", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(back["data"]["source"], "company");
    assert_eq!(back["data"]["version"], 1);
    assert_eq!(back["data"]["layout"]["cards"][0]["title"], "Padrão");

    let (_, owners_own) = send(&owner, "GET", "/dashboard", None).await;
    assert_eq!(owners_own["data"]["source"], "company");
    let updated_at = default["data"]["updated_at"].as_str().unwrap();
    assert!(updated_at.ends_with("-03:00"), "{updated_at}");
    assert!(!updated_at.contains('.'), "{updated_at}");

    for bad in [
        json!({ "layout": sample(), "version": "1" }),
        json!({ "layout": sample(), "version": 1.5 }),
        json!({ "layout": sample(), "version": 4_294_967_296_i64 }),
    ] {
        let (status, body) = send(&member, "PUT", "/dashboard", Some(bad.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}: {body}");
    }
    for layout in [
        json!(null),
        json!("x"),
        json!([]),
        json!({ "schema_version": 2, "cards": [] }),
    ] {
        let (status, body) = send(
            &member,
            "PUT",
            "/dashboard",
            put(layout.clone(), Value::Null),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{layout}: {body}");
        assert_eq!(body["error"]["field"], "layout");
    }
    assert_eq!(rows(&pool).await, (0, 1));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_the_same_user_keeps_one_layout_per_company(pool: PgPool) {
    let (first, second, user) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let in_first = api(&pool, person(first, user, true));
    let in_second = api(&pool, person(second, user, false));

    send(
        &in_first,
        "PUT",
        "/dashboard",
        put(small("Primeira"), Value::Null),
    )
    .await;
    send(
        &in_first,
        "PUT",
        "/dashboard/default",
        put(small("Padrão 1"), Value::Null),
    )
    .await;
    let (status, body) = send(
        &in_second,
        "PUT",
        "/dashboard",
        put(small("Segunda"), Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = send(&in_second, "GET", "/dashboard/default", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (_, read) = send(&in_second, "GET", "/dashboard", None).await;
    assert_eq!(read["data"]["layout"]["cards"][0]["title"], "Segunda");
    send(&in_second, "DELETE", "/dashboard", None).await;
    let (_, fallback) = send(&in_second, "GET", "/dashboard", None).await;
    assert_eq!(fallback["data"]["source"], "none");
    let (_, kept) = send(&in_first, "GET", "/dashboard", None).await;
    assert_eq!(kept["data"]["layout"]["cards"][0]["title"], "Primeira");
    assert_eq!(rows(&pool).await, (1, 1));
}

async fn member_layout_at(pool: &PgPool, company: Uuid, user: Uuid) -> DateTime<Utc> {
    let request = json!({ "layout": small("x"), "version": null });
    let app = api(pool, person(company, user, false));
    let (status, body) = send(&app, "PUT", "/dashboard", Some(request)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    sqlx::query_scalar(
        "SELECT updated_at FROM dashboard.member_layouts WHERE company_id = $1 AND user_id = $2",
    )
    .bind(company)
    .bind(user)
    .fetch_one(pool)
    .await
    .unwrap()
}

fn removed(company: Uuid, user: Uuid, at: DateTime<Utc>) -> EventEnvelope {
    let mut event = EventEnvelope::new(
        &Actor::system(None, company),
        &MemberRemoved {
            company_id: company,
            user_id: user,
        },
    );
    event.occurred_at = at;
    event
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_member_removed_deletes_at_the_same_instant_and_keeps_a_microsecond_later(pool: PgPool) {
    let company = Uuid::now_v7();
    let (same, later, absent) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let same_at = member_layout_at(&pool, company, same).await;
    let later_at = member_layout_at(&pool, company, later).await;

    deliver(&pool, &removed(company, same, same_at)).await;
    deliver(
        &pool,
        &removed(company, later, later_at - Duration::microseconds(1)),
    )
    .await;
    let nothing = removed(company, absent, Utc::now());
    deliver(&pool, &nothing).await;
    deliver(&pool, &nothing).await;

    let repository = repository(&pool);
    assert!(
        repository
            .find(company, Scope::Member(same))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repository
            .find(company, Scope::Member(later))
            .await
            .unwrap()
            .is_some()
    );
    let records: Vec<Value> = actions(&pool)
        .await
        .into_iter()
        .filter(|r| r["action"] == "dashboard.member_removed")
        .collect();
    let counts: Vec<_> = records
        .iter()
        .map(|r| {
            (
                r["entity_id"].clone(),
                r["after"].clone(),
                r["subject_ids"].clone(),
            )
        })
        .collect();
    assert_eq!(
        counts,
        [
            (json!(same), json!({ "deleted_layouts": 1 }), json!([same])),
            (
                json!(later),
                json!({ "deleted_layouts": 0 }),
                json!([later])
            ),
            (
                json!(absent),
                json!({ "deleted_layouts": 0 }),
                json!([absent])
            ),
        ]
    );
    assert!(records.iter().all(|r| r["entity"] == "member"));
    assert!(records.iter().all(|r| r["before"].is_null()));
    assert!(records.iter().all(|r| r["company_id"] == json!(company)));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_user_and_company_purges_count_what_they_delete_once(pool: PgPool) {
    let (company, other, user, colleague) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    member_layout_at(&pool, company, user).await;
    member_layout_at(&pool, other, user).await;
    member_layout_at(&pool, company, colleague).await;
    let owner = api(&pool, person(company, colleague, true));
    send(
        &owner,
        "PUT",
        "/dashboard/default",
        put(small("Padrão"), Value::Null),
    )
    .await;
    let purged_user = EventEnvelope::new(&Caller::system(None), &UserPurged { user_id: user });
    let purged_company = EventEnvelope::new(
        &Caller::system(None),
        &CompanyPurged {
            company_id: company,
        },
    );

    deliver(&pool, &purged_user).await;
    deliver(&pool, &purged_user).await;
    deliver(&pool, &purged_company).await;
    deliver(&pool, &purged_company).await;

    assert_eq!(rows(&pool).await, (0, 0));
    let records = actions(&pool).await;
    let by = |action: &str| -> Vec<Value> {
        records
            .iter()
            .filter(|r| r["action"] == action)
            .cloned()
            .collect()
    };
    let users = by("dashboard.user_purged");
    assert_eq!(users.len(), 1);
    assert_eq!(users[0]["entity"], "user");
    assert_eq!(users[0]["entity_id"], json!(user));
    assert_eq!(users[0]["after"], json!({ "deleted_layouts": 2 }));
    assert_eq!(users[0]["subject_ids"], json!([user]));
    let companies = by("dashboard.company_purged");
    assert_eq!(companies.len(), 1);
    assert_eq!(companies[0]["entity"], "company");
    assert_eq!(companies[0]["entity_id"], json!(company));
    assert_eq!(companies[0]["after"], json!({ "deleted_layouts": 2 }));
    assert_eq!(companies[0]["subject_ids"], json!([]));
    let inbox: i64 = sqlx::query_scalar("SELECT count(*) FROM dashboard.inbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(inbox, 2);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_stored_input_is_validated_at_the_http_edge(pool: PgPool) {
    let app = api(&pool, person(Uuid::now_v7(), Uuid::now_v7(), false));
    let id = Uuid::now_v7();
    let card = |change: &dyn Fn(&mut Value)| {
        let mut layout = json!({
            "schema_version": 1,
            "cards": [{ "id": id, "type": "number", "title": null,
                        "x": 0, "y": 0, "w": 3, "h": 2, "metrics": [] }]
        });
        change(&mut layout["cards"][0]);
        layout
    };
    let cases: Vec<(Value, &str)> = vec![
        (card(&|c| c["x"] = json!(i64::MAX)), "card 1, w"),
        (
            card(&|c| c["x"] = json!(9_007_199_254_740_991_i64)),
            "card 1, w",
        ),
        (card(&|c| c["x"] = json!(u64::MAX)), "card 1, x"),
        (card(&|c| c["x"] = json!(1.0)), "card 1, x"),
        (card(&|c| c["y"] = json!(501)), "card 1, y"),
        (
            card(&|c| c["title"] = json!("ã".repeat(61))),
            "card 1, title",
        ),
        (card(&|c| c["title"] = json!("a\u{202E}b")), "card 1, title"),
        (card(&|c| c["title"] = json!("a\u{0}b")), "card 1, title"),
        (card(&|c| c["title"] = json!(7)), "card 1, title"),
        (card(&|c| c["owner"] = json!(true)), "card 1"),
        (
            card(&|c| c["metrics"] = json!([{ "metric": "Stock.Total" }])),
            "card 1, metrics[0].metric",
        ),
        (
            card(&|c| c["metrics"] = json!([{ "metric": "stock" }])),
            "card 1, metrics[0].metric",
        ),
        (
            card(&|c| c["metrics"] = json!([{ "metric": "a.b.c.d.e.f" }])),
            "card 1, metrics[0].metric",
        ),
        (
            card(&|c| c["metrics"] = json!([{ "metric": "stock.total", "per": "partner" }])),
            "card 1, metrics[0]",
        ),
        (
            card(&|c| c["metrics"] = json!([{ "metric": "stock.total", "product_id": "x" }])),
            "card 1, metrics[0]",
        ),
        (
            card(&|c| {
                c["type"] = json!("formula");
                c["formula"] =
                    json!({ "format": "brl", "decimals": 2, "expression": { "const": 2.5 } });
            }),
            "card 1, formula.expression",
        ),
        (
            card(&|c| {
                c["type"] = json!("formula");
                c["formula"] =
                    json!({ "format": "brl", "decimals": 2, "expression": { "const": "1e5" } });
            }),
            "card 1, formula.expression",
        ),
        (
            card(&|c| {
                c["type"] = json!("formula");
                c["formula"] = json!({ "format": "brl", "decimals": 2,
                "expression": { "metric": { "metric": "stock.total", "per": "product" } } });
            }),
            "card 1, formula.expression",
        ),
        (
            card(&|c| {
                c["type"] = json!("formula");
                c["formula"] =
                    json!({ "format": "brl", "decimals": 3, "expression": { "const": "1" } });
            }),
            "card 1, formula.decimals",
        ),
    ];
    for (layout, onde) in cases {
        let (status, body) =
            send(&app, "PUT", "/dashboard", put(layout.clone(), Value::Null)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{layout}: {body}");
        assert_eq!(body["error"]["code"], "invalid");
        assert_eq!(body["error"]["field"], "layout");
        assert_eq!(
            body["error"]["message"],
            format!("Painel inválido: {onde}."),
            "{layout}"
        );
    }
    assert_eq!(rows(&pool).await, (0, 0));

    let accepted = card(&|c| {
        c["title"] = json!(format!("  {}  ", "ã".repeat(60)));
        c["x"] = json!(9);
        c["metrics"] = json!([{ "metric": "finance.payable.overdue.amount", "product_id": null, "per": null }]);
    });
    let (status, body) = send(&app, "PUT", "/dashboard", put(accepted, Value::Null)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let card = &body["data"]["layout"]["cards"][0];
    assert_eq!(card["title"], json!("ã".repeat(60)));
    assert_eq!(
        card["metrics"],
        json!([{ "metric": "finance.payable.overdue.amount" }])
    );
    let stored: Value = sqlx::query_scalar("SELECT layout FROM dashboard.member_layouts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, body["data"]["layout"]);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_the_largest_layout_the_contract_allows_is_larger_than_the_body_limit(pool: PgPool) {
    let app = api(&pool, person(Uuid::now_v7(), Uuid::now_v7(), false));
    let cards: Vec<Value> = (0..40)
        .map(|n| {
            json!({ "id": Uuid::now_v7(), "type": "bar", "title": "t".repeat(60),
                    "x": 0, "y": n, "w": 12, "h": 24,
                    "metrics": (0..20).map(|_| json!({ "metric": "scale.outbound.net_weight", "product_id": Uuid::now_v7() }))
                        .collect::<Vec<_>>() })
        })
        .collect();
    let layout = json!({ "schema_version": 1, "cards": cards });
    assert!(crate::application::document::parse(&layout).is_ok());
    let size = json!({ "layout": layout, "version": null })
        .to_string()
        .len();

    let (status, body) = send(&app, "PUT", "/dashboard", put(layout, Value::Null)).await;

    assert!(size > crate::infra::http::BODY_LIMIT, "{size}");
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}
