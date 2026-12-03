use std::collections::BTreeSet;

use axum::Router;
use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use axum::middleware::Next;
use chrono::Utc;
use chrono_tz::America::Sao_Paulo;
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::saved_product;
use crate::application::ports::fakes::FakeDirectory;
use crate::application::repositories::{
    GrainStock, StockBalanceFilter, StockBalanceRepository, StockTotals,
};
use crate::enterprise::entities::Product;
use crate::enterprise::entities::product::tests::{diesel, soybean};
use crate::enterprise::value_objects::{Crop, MeasurementUnit, ProductCategory};
use crate::infra::database::PgStockBalanceRepository;

fn corn(company_id: Uuid) -> Product {
    Product::new(
        company_id,
        "Milho",
        ProductCategory::Grain(Crop::Corn),
        MeasurementUnit::Kilogram,
    )
    .unwrap()
}

async fn put(
    pool: &PgPool,
    company_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    quantity: i64,
    value: i64,
) {
    sqlx::query(
        "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value) \
         VALUES ($1, $2, $3, NULL, $4, $5)",
    )
    .bind(company_id)
    .bind(product_id)
    .bind(owner_id)
    .bind(quantity)
    .bind(value)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn summarizes_each_grain_product_of_the_company_with_zeros_and_owing(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let other = Uuid::now_v7();
    let soybean = saved_product(&pool, soybean(company_id)).await;
    let corn = saved_product(&pool, corn(company_id)).await;
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let removed = saved_product(&pool, soybean_named(company_id, "Soja velha")).await;
    sqlx::query("UPDATE inventory.products SET deleted_at = now() WHERE id = $1")
        .bind(removed.id())
        .execute(&pool)
        .await
        .unwrap();
    let theirs = saved_product(&pool, soybean_named(other, "Soja")).await;
    put(&pool, company_id, soybean.id(), None, 114_000, 0).await;
    put(
        &pool,
        company_id,
        soybean.id(),
        Some(Uuid::now_v7()),
        45_000,
        0,
    )
    .await;
    put(
        &pool,
        company_id,
        soybean.id(),
        Some(Uuid::now_v7()),
        -12_000,
        0,
    )
    .await;
    put(&pool, company_id, fuel.id(), None, 3_000, 900).await;
    put(&pool, other, theirs.id(), None, 999, 0).await;

    let products = PgStockBalanceRepository::new(pool.clone())
        .summarize_grain(company_id)
        .await
        .unwrap();

    assert_eq!(
        products,
        [
            GrainStock {
                product_id: corn.id(),
                product_name: "Milho".into(),
                total: 0,
                own: 0,
                partners: 0,
                partners_owing: 0,
            },
            GrainStock {
                product_id: soybean.id(),
                product_name: "Soja".into(),
                total: 147_000,
                own: 114_000,
                partners: 33_000,
                partners_owing: -12_000,
            },
        ]
    );
}

fn soybean_named(company_id: Uuid, name: &str) -> Product {
    Product::new(
        company_id,
        name,
        ProductCategory::Grain(Crop::Soybean),
        MeasurementUnit::Kilogram,
    )
    .unwrap()
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn totals_sum_what_the_list_returns_for_one_product(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let producer = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let soybean = saved_product(&pool, soybean(company_id)).await;
    put(&pool, company_id, fuel.id(), None, 3_000, 1_800).await;
    put(&pool, company_id, fuel.id(), Some(producer), 1_000, 600).await;
    put(&pool, company_id, fuel.id(), Some(Uuid::now_v7()), 0, 0).await;
    put(&pool, company_id, soybean.id(), None, 10_000, 0).await;
    put(&pool, company_id, soybean.id(), Some(producer), -4_000, 0).await;
    put(&pool, Uuid::now_v7(), fuel.id(), None, 7_000, 70).await;
    let repository = PgStockBalanceRepository::new(pool.clone());
    let of = |product_id| StockBalanceFilter {
        product_id: Some(product_id),
        ..StockBalanceFilter::default()
    };

    let fuel_totals = repository.totals(company_id, &of(fuel.id())).await.unwrap();
    let hidden = repository
        .totals(
            company_id,
            &StockBalanceFilter {
                include_hidden: true,
                ..of(fuel.id())
            },
        )
        .await
        .unwrap();
    let owner = repository
        .totals(
            company_id,
            &StockBalanceFilter {
                owner_id: Some(producer),
                ..of(fuel.id())
            },
        )
        .await
        .unwrap();
    let grain = repository
        .totals(company_id, &of(soybean.id()))
        .await
        .unwrap();
    let negative = repository
        .totals(
            company_id,
            &StockBalanceFilter {
                negative: true,
                ..of(soybean.id())
            },
        )
        .await
        .unwrap();
    let empty = repository
        .totals(company_id, &of(Uuid::now_v7()))
        .await
        .unwrap();

    assert_eq!(
        fuel_totals,
        StockTotals {
            quantity: 4_000,
            value: 2_400,
            count: 2
        }
    );
    assert_eq!(hidden.count, 3);
    assert_eq!((owner.quantity, owner.value, owner.count), (1_000, 600, 1));
    assert_eq!((grain.quantity, grain.count), (6_000, 2));
    assert_eq!((negative.quantity, negative.count), (-4_000, 1));
    assert_eq!(empty, StockTotals::default());
}

fn api(pool: &PgPool, actor: Actor) -> Router {
    let ports = FakeDirectory::new();
    crate::infra::http::router(pool.clone(), ports.clone(), ports.clone(), ports).layer(
        axum::middleware::from_fn(move |mut request: Request, next: Next| {
            let actor = actor.clone();
            async move {
                request.extensions_mut().insert(actor.caller().clone());
                request.extensions_mut().insert(actor);
                next.run(request).await
            }
        }),
    )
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
async fn the_summary_route_answers_grain_totals_without_cache_and_checks_the_permission(
    pool: PgPool,
) {
    let company_id = Uuid::now_v7();
    let soybean = saved_product(&pool, soybean(company_id)).await;
    put(&pool, company_id, soybean.id(), None, 5_000, 0).await;
    put(
        &pool,
        company_id,
        soybean.id(),
        Some(Uuid::now_v7()),
        -2_000,
        0,
    )
    .await;

    let (status, cache, body) = get(
        &api(&pool, key(company_id, &["stock_balance:read"])),
        "/stock-balances/summary",
    )
    .await;
    let (denied, _, _) = get(
        &api(&pool, key(company_id, &["movement:read"])),
        "/stock-balances/summary",
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(
        body["data"]["date"],
        json!(
            Utc::now()
                .with_timezone(&Sao_Paulo)
                .date_naive()
                .to_string()
        )
    );
    assert!(body["data"]["as_of"].as_str().unwrap().ends_with("-03:00"));
    assert_eq!(
        body["data"]["products"],
        json!([{
            "product_id": soybean.id(),
            "product_name": "Soja",
            "total": 3000,
            "own": 5000,
            "partners": -2000,
            "partners_owing": -2000
        }])
    );
    assert_eq!(denied, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_totals_route_requires_a_product(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    put(&pool, company_id, fuel.id(), None, 3_000, 1_800).await;
    let app = api(&pool, key(company_id, &["stock_balance:read"]));

    let (missing, _, missing_body) = get(&app, "/stock-balances/totals").await;
    let (status, _, body) = get(
        &app,
        &format!("/stock-balances/totals?product_id={}", fuel.id()),
    )
    .await;

    assert_eq!(missing, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(missing_body["error"]["field"], json!("product_id"));
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["data"],
        json!({ "product_id": fuel.id(), "quantity": 3000, "value": 1800, "count": 1 })
    );
}
