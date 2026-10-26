use std::collections::{BTreeSet, HashSet};

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::{Actor, Caller, CallerKind};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::usecases::fixtures::World;
use crate::infra::database::testing::{actions, migrate};

enum As {
    Owner,
    Member(&'static [&'static str]),
    Key(&'static [&'static str]),
    Stranger,
}

struct Api {
    router: Router,
    world: World,
    pool: PgPool,
}

async fn api(pool: &PgPool) -> Api {
    migrate(pool).await;
    let world = World::new();
    Api {
        router: router(
            pool.clone(),
            world.finance.clone(),
            world.tickets.clone(),
            world.products.clone(),
        ),
        world,
        pool: pool.clone(),
    }
}

impl Api {
    async fn call(
        &self,
        who: As,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        let granted = |values: &[&str]| -> BTreeSet<String> {
            values.iter().map(|value| value.to_string()).collect()
        };
        let company_id = self.world.company_id;
        let user_id = Uuid::now_v7();
        let (caller, actor) = match who {
            As::Owner => (
                Caller::new(None, CallerKind::User(user_id)),
                Actor::user(None, user_id, company_id, true, BTreeSet::new()),
            ),
            As::Member(permissions) => (
                Caller::new(None, CallerKind::User(user_id)),
                Actor::user(None, user_id, company_id, false, granted(permissions)),
            ),
            As::Key(permissions) => (
                Caller::new(None, CallerKind::Integration(user_id)),
                Actor::integration(None, user_id, company_id, granted(permissions)),
            ),
            As::Stranger => (
                Caller::new(None, CallerKind::User(user_id)),
                Actor::user(None, user_id, Uuid::now_v7(), true, BTreeSet::new()),
            ),
        };
        request.extensions_mut().insert(caller);
        request.extensions_mut().insert(actor);
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn owner(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.call(As::Owner, method, uri, body).await
    }

    async fn spec_list(&self) -> (StatusCode, Value) {
        let world = &self.world;
        self.owner(
            Method::PUT,
            "/drying/cost-items",
            Some(json!({ "items": [
                { "category_id": world.lenha, "share": 100 },
                { "category_id": world.energia, "share": 80 },
                { "category_id": world.agua, "share": 100 },
                { "category_id": world.salarios, "share": 100 },
            ]})),
        )
        .await
    }
}

#[sqlx::test(migrations = false)]
async fn saves_the_cost_list_in_order_and_answers_it_with_names(pool: PgPool) {
    let api = api(&pool).await;

    let (status, saved) = api.spec_list().await;
    let (_, read) = api.owner(Method::GET, "/drying/cost-items", None).await;

    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved, read);
    let items = read["data"]["items"].as_array().unwrap();
    let names: Vec<&str> = items
        .iter()
        .map(|item| item["category_name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Lenha", "Energia", "Água", "Salários da secagem"]);
    assert_eq!(items[1]["share"], 80);
    assert_eq!(items[1]["category_id"], api.world.energia.to_string());
    let records = actions(&api.pool, "drying.cost_items.update").await;
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["after"]["items"][0]["share"], 100);
}

#[sqlx::test(migrations = false)]
async fn refuses_a_bad_list_with_the_field_of_the_item(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let put = |items: Value| {
        api.owner(
            Method::PUT,
            "/drying/cost-items",
            Some(json!({ "items": items })),
        )
    };

    let (share, share_error) = put(json!([
        { "category_id": world.lenha, "share": 100 },
        { "category_id": world.energia, "share": 101 },
    ]))
    .await;
    let (income, income_error) = put(json!([{ "category_id": world.venda, "share": 10 }])).await;
    let (twice, twice_error) = put(json!([
        { "category_id": world.lenha, "share": 100 },
        { "category_id": world.lenha, "share": 50 },
    ]))
    .await;
    let (unknown_category, _) = put(json!([{ "category_id": Uuid::now_v7(), "share": 10 }])).await;
    let (unknown_field, _) =
        put(json!([{ "category_id": world.lenha, "share": 10, "x": 1 }])).await;

    assert_eq!(share, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        share_error["error"],
        json!({ "code": "invalid", "message": "Informe um percentual entre 1 e 100.", "field": "items.1.share" })
    );
    assert_eq!(income, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(income_error["error"]["field"], "items.0.category_id");
    assert_eq!(
        income_error["error"]["message"],
        "Só categorias de despesa entram no custo da secagem."
    );
    assert_eq!(twice, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        twice_error["error"]["message"],
        "Esta categoria já está no custo."
    );
    assert_eq!(unknown_category, StatusCode::NOT_FOUND);
    assert_eq!(unknown_field, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn reports_the_cost_per_sack_of_the_period_against_the_fee(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    api.spec_list().await;
    world.expense(world.lenha, "2026-02-10", 5_000_000);
    world.expense(world.energia, "2026-03-10", 3_000_000);
    world.expense(world.agua, "2026-04-30", 200_000);
    world.expense(world.salarios, "2026-02-01", 2_400_000);
    world.received(world.soja, "2026-03-01", 12_000_000, 7_500_000);
    world.fee(120);

    let (status, report) = api
        .owner(
            Method::GET,
            "/drying/reports/cost?from=2026-02-01&to=2026-04-30",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{report}");
    let data = &report["data"];
    assert_eq!(data["from"], "2026-02-01");
    assert_eq!(data["to"], "2026-04-30");
    assert_eq!(
        data["items"][1],
        json!({
            "category_id": world.energia,
            "category_name": "Energia",
            "total": 3_000_000,
            "share": 80,
            "counted": 2_400_000,
        })
    );
    for (field, value) in [
        ("cost", json!(10_000_000)),
        ("received_kg", json!(12_000_000)),
        ("dried_kg", json!(7_500_000)),
        ("received_sacks", json!(20_000_000)),
        ("dried_sacks", json!(12_500_000)),
        ("cost_per_received_sack", json!(50)),
        ("cost_per_dried_sack", json!(80)),
        ("fee_per_sack", json!(120)),
        ("difference_per_sack", json!(70)),
    ] {
        assert_eq!(data[field], value, "{field}");
    }
    assert_eq!(
        data["products"],
        json!([{
            "product_id": world.soja,
            "product_name": "Soja",
            "received_kg": 12_000_000,
            "dried_kg": 7_500_000,
        }])
    );
}

#[sqlx::test(migrations = false)]
async fn without_grain_or_fee_the_report_answers_nulls(pool: PgPool) {
    let api = api(&pool).await;

    let (status, report) = api
        .owner(
            Method::GET,
            "/drying/reports/cost?from=2026-02-01&to=2026-04-30",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{report}");
    for field in [
        "cost_per_received_sack",
        "cost_per_dried_sack",
        "fee_per_sack",
        "difference_per_sack",
    ] {
        assert!(report["data"][field].is_null(), "{field}");
    }
    assert_eq!(report["data"]["cost"], 0);
    assert_eq!(report["data"]["items"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn the_report_needs_both_dates_with_from_not_after_to(pool: PgPool) {
    let api = api(&pool).await;

    let (reversed, error) = api
        .owner(
            Method::GET,
            "/drying/reports/cost?from=2026-04-30&to=2026-02-01",
            None,
        )
        .await;
    let (missing, _) = api
        .owner(Method::GET, "/drying/reports/cost?from=2026-02-01", None)
        .await;
    let (malformed, _) = api
        .owner(
            Method::GET,
            "/drying/reports/cost?from=01/02/2026&to=2026-04-30",
            None,
        )
        .await;

    assert_eq!(reversed, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error["error"]["message"],
        "A data inicial não pode ser depois da final."
    );
    assert_eq!(error["error"]["field"], "from");
    assert_eq!(missing, StatusCode::BAD_REQUEST);
    assert_eq!(malformed, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn each_route_needs_its_permission_and_keys_may_hold_it(pool: PgPool) {
    let api = api(&pool).await;
    let routes: [(&'static [&'static str], Method, &str, Option<Value>); 3] = [
        (
            &["drying_cost:read"],
            Method::GET,
            "/drying/cost-items",
            None,
        ),
        (
            &["drying_cost:update"],
            Method::PUT,
            "/drying/cost-items",
            Some(json!({ "items": [] })),
        ),
        (
            &["drying_cost:read"],
            Method::GET,
            "/drying/reports/cost?from=2026-02-01&to=2026-04-30",
            None,
        ),
    ];

    for (granted, method, uri, body) in routes {
        let unrelated: &'static [&'static str] = if granted == ["drying_cost:read"] {
            &["drying_cost:update"]
        } else {
            &["drying_cost:read"]
        };
        let (nobody, _) = api
            .call(As::Member(unrelated), method.clone(), uri, body.clone())
            .await;
        let (member, _) = api
            .call(As::Member(granted), method.clone(), uri, body.clone())
            .await;
        let (key, _) = api
            .call(As::Key(granted), method.clone(), uri, body.clone())
            .await;

        assert_eq!(nobody, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(member, StatusCode::OK, "{method} {uri}");
        assert_eq!(key, StatusCode::OK, "{method} {uri}");
    }
}

#[sqlx::test(migrations = false)]
async fn another_company_never_sees_the_list(pool: PgPool) {
    let api = api(&pool).await;
    api.spec_list().await;

    let (status, list) = api
        .call(As::Stranger, Method::GET, "/drying/cost-items", None)
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["data"]["items"], json!([]));
}

fn spec() -> Value {
    serde_json::to_value(ApiDoc::openapi()).unwrap()
}

#[test]
fn every_operation_has_a_unique_drying_id_the_company_header_and_its_errors() {
    let spec = spec();
    let mut ids = HashSet::new();
    for (path, methods) in spec["paths"].as_object().unwrap() {
        for (method, operation) in methods.as_object().unwrap() {
            let id = operation["operationId"].as_str().unwrap();
            assert!(id.starts_with("drying_"), "{method} {path}: {id}");
            assert!(ids.insert(id.to_string()), "{id} repeats");
            assert_eq!(
                operation["parameters"][0]["$ref"], COMPANY_HEADER,
                "{method} {path}"
            );
            for status in ["400", "401", "403", "404", "500"] {
                assert!(
                    operation["responses"][status].is_object(),
                    "{method} {path} lacks {status}"
                );
            }
        }
    }
    assert_eq!(ids.len(), 3);
}

#[test]
fn always_present_nullable_fields_are_required() {
    let spec = spec();
    let schemas = &spec["components"]["schemas"];
    for (schema, fields) in [
        ("CostItemData", &["category_name"][..]),
        ("ReportItemData", &["category_name"][..]),
        (
            "CostReportData",
            &[
                "cost_per_received_sack",
                "cost_per_dried_sack",
                "fee_per_sack",
                "difference_per_sack",
            ][..],
        ),
    ] {
        let required = schemas[schema]["required"].as_array().unwrap();
        for field in fields {
            assert!(required.contains(&json!(field)), "{schema}.{field}");
        }
    }
}
