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
            world.memberships.clone(),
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
    for share in [
        json!(50.5),
        json!(4_294_967_396_i64),
        json!(-3_000_000_000_i64),
    ] {
        let (status, error) = put(json!([{ "category_id": world.lenha, "share": share }])).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{share}");
        assert_eq!(
            error["error"],
            json!({ "code": "invalid", "message": "Informe um percentual entre 1 e 100.", "field": "items.0.share" })
        );
    }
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
    assert_eq!(ids.len(), 24);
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
        ("DryerData", &["deleted_at"][..]),
        ("SiloData", &["deleted_at"][..]),
        (
            "ReadingData",
            &["moisture_in", "moisture_out", "silo_id", "silo_name"][..],
        ),
        (
            "ShiftSummaryData",
            &[
                "dryer_name",
                "operator_name",
                "helper_name",
                "product_id",
                "product_name",
                "notes",
                "avg_moisture_in",
                "avg_moisture_out",
                "points_removed",
            ][..],
        ),
        ("ShiftData", &["temperature_names"][..]),
    ] {
        let required = schemas[schema]["required"]
            .as_array()
            .or_else(|| schemas[schema]["allOf"][1]["required"].as_array())
            .unwrap_or_else(|| panic!("{schema}: {}", schemas[schema]));
        for field in fields {
            assert!(required.contains(&json!(field)), "{schema}.{field}");
        }
    }
}

impl Api {
    async fn open(&self, who: As, dryer_id: Uuid, body: Value) -> (StatusCode, Value) {
        let mut request = json!({ "dryer_id": dryer_id, "date": "2026-03-15", "period": "day" });
        for (key, value) in body.as_object().unwrap() {
            request[key] = value.clone();
        }
        self.call(who, Method::POST, "/drying-shifts", Some(request))
            .await
    }

    async fn dryer(&self, name: &str) -> Uuid {
        let (status, body) = self
            .owner(Method::POST, "/dryers", Some(json!({ "name": name })))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["data"]["id"].as_str().unwrap().parse().unwrap()
    }

    async fn silo(&self, name: &str) -> Uuid {
        let (status, body) = self
            .owner(Method::POST, "/silos", Some(json!({ "name": name })))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["data"]["id"].as_str().unwrap().parse().unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn registers_lists_renames_and_removes_dryers_and_silos(pool: PgPool) {
    let api = api(&pool).await;

    let (status, created) = api
        .owner(
            Method::POST,
            "/dryers",
            Some(json!({ "name": " Secador 1 ", "temperature_names": ["Entrada", "Massa", "Saída"] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["data"]["name"], "Secador 1");
    assert_eq!(
        created["data"]["temperature_names"],
        json!(["Entrada", "Massa", "Saída"])
    );
    let id = created["data"]["id"].as_str().unwrap().to_string();
    let (default_names, _) = (api.dryer("Secador 2").await, ());
    let (_, second) = api
        .owner(Method::GET, &format!("/dryers/{default_names}"), None)
        .await;
    assert_eq!(second["data"]["temperature_names"][2], "Temperatura 3");

    let (status, taken) = api
        .owner(
            Method::POST,
            "/dryers",
            Some(json!({ "name": "secador 1" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(taken["error"]["code"], "dryer_name_in_use");
    assert_eq!(
        taken["error"]["message"],
        "Já existe um secador com este nome."
    );

    let (status, renamed) = api
        .owner(
            Method::PATCH,
            &format!("/dryers/{id}"),
            Some(json!({ "name": "Secador A" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(renamed["data"]["name"], "Secador A");
    let (status, _) = api
        .owner(
            Method::PATCH,
            &format!("/dryers/{id}"),
            Some(json!({ "x": 1 })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (_, list) = api
        .owner(Method::GET, "/dryers?search=secador%20a", None)
        .await;
    assert_eq!(list["meta"]["total"], 1);
    assert_eq!(list["data"][0]["name"], "Secador A");

    let (status, removed) = api
        .owner(Method::DELETE, &format!("/dryers/{id}"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(removed["data"]["deleted_at"].is_string());
    let (_, list) = api.owner(Method::GET, "/dryers", None).await;
    assert_eq!(list["meta"]["total"], 1);
    let (status, _) = api
        .owner(Method::POST, &format!("/dryers/{id}/purge"), None)
        .await;
    assert_eq!(status, StatusCode::OK);

    let silo = api.silo("Silo 3").await;
    let (status, taken) = api
        .owner(Method::POST, "/silos", Some(json!({ "name": "SILO 3" })))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(taken["error"]["code"], "silo_name_in_use");
    let (_, list) = api.owner(Method::GET, "/silos", None).await;
    assert_eq!(list["data"][0]["id"], json!(silo));
    let records = actions(&api.pool, "drying.dryer.register").await;
    assert_eq!(records.len(), 2);
    assert_eq!(actions(&api.pool, "drying.silo.register").await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_shift_follows_the_paper_sheet_with_readings_averages_and_names(pool: PgPool) {
    let api = api(&pool).await;
    let dryer = api.dryer("Secador 1").await;
    let silo = api.silo("Silo 3").await;
    api.world.add_member(Uuid::nil(), "Carlos");

    let (status, opened) = api
        .open(
            As::Owner,
            dryer,
            json!({
                "operator_user_id": Uuid::nil(),
                "helper_name": "João",
                "product_id": api.world.soja,
                "readings": [{
                    "read_at": "2026-03-15T07:30:00-03:00",
                    "moisture_in": 18.5,
                    "moisture_out": "13.5",
                    "temperatures": [85.0, "42.0", 38],
                    "silo_id": silo
                }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{opened}");
    let shift = &opened["data"];
    assert_eq!(shift["starts_at"], "2026-03-15T10:00:00Z");
    assert_eq!(shift["ends_at"], "2026-03-15T22:00:00Z");
    assert_eq!(shift["period"], "day");
    assert_eq!(shift["dryer_name"], "Secador 1");
    assert_eq!(shift["operator_name"], "Carlos");
    assert_eq!(shift["product_name"], "Soja");
    assert_eq!(shift["helper_name"], "João");
    assert_eq!(
        shift["temperature_names"],
        json!(["Temperatura 1", "Temperatura 2", "Temperatura 3"])
    );
    assert_eq!(shift["readings"][0]["read_at"], "2026-03-15T10:30:00Z");
    assert_eq!(shift["readings"][0]["moisture_in"], "18.5");
    assert_eq!(
        shift["readings"][0]["temperatures"],
        json!(["85", "42", "38"])
    );
    assert_eq!(shift["readings"][0]["silo_name"], "Silo 3");
    assert_eq!(shift["avg_moisture_in"], "18.5");
    assert_eq!(shift["points_removed"], "5");
    let id = shift["id"].as_str().unwrap().to_string();

    let (status, added) = api
        .call(
            As::Owner,
            Method::POST,
            &format!("/drying-shifts/{id}/readings"),
            Some(json!({ "read_at": "2026-03-15T08:00:00-03:00", "moisture_in": "18.6", "moisture_out": "13.3" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{added}");
    assert_eq!(
        added["data"]["readings"][1]["temperatures"],
        json!([null, null, null])
    );
    assert_eq!(added["data"]["avg_moisture_in"], "18.6");
    assert_eq!(added["data"]["avg_moisture_out"], "13.4");
    assert_eq!(added["data"]["points_removed"], "5.2");

    let (status, got) = api
        .owner(Method::GET, &format!("/drying-shifts/{id}"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got["data"]["readings"].as_array().unwrap().len(), 2);
    assert_eq!(got["data"]["version"], 2);

    let (_, list) = api
        .owner(Method::GET, &format!("/drying-shifts?dryer_id={dryer}&from=2026-03-15&to=2026-03-15&period=day&operator_user_id={}&product_id={}", Uuid::nil(), api.world.soja), None)
        .await;
    assert_eq!(list["meta"]["total"], 1);
    assert_eq!(list["data"][0]["reading_count"], 2);
    assert_eq!(list["data"][0]["points_removed"], "5.2");
    assert!(list["data"][0].get("readings").is_none());
    let (_, none) = api
        .owner(Method::GET, "/drying-shifts?period=night", None)
        .await;
    assert_eq!(none["meta"]["total"], 0);

    let records = actions(&api.pool, "drying.shift.register").await;
    assert_eq!(
        records[0]["personal_fields"],
        json!(["/helper_name", "/notes"])
    );
    assert_eq!(actions(&api.pool, "drying.reading.add").await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_log_answers_its_errors_with_their_codes_and_messages(pool: PgPool) {
    let api = api(&pool).await;
    let dryer = api.dryer("Secador 1").await;
    let (_, opened) = api.open(As::Owner, dryer, json!({})).await;
    let id = opened["data"]["id"].as_str().unwrap().to_string();
    let add = |body: Value| {
        let uri = format!("/drying-shifts/{id}/readings");
        let api = &api;
        async move { api.call(As::Owner, Method::POST, &uri, Some(body)).await }
    };

    let (status, again) = api.open(As::Owner, dryer, json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        again["error"],
        json!({ "code": "shift_exists", "message": "Este turno já foi aberto." })
    );

    let (status, body) =
        add(json!({ "read_at": "2026-03-15T07:40:00-03:00", "moisture_in": 18 })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["field"], "read_at");
    assert_eq!(
        body["error"]["message"],
        "Escolha um horário da grade: na hora cheia ou na meia hora."
    );
    let (_, body) = add(json!({ "read_at": "2026-03-15T19:30:00-03:00", "moisture_in": 18 })).await;
    assert_eq!(
        body["error"]["message"],
        "O horário está fora do turno: 07:00 às 19:00."
    );
    let (_, body) =
        add(json!({ "read_at": "2026-03-15T07:00:00-03:00", "moisture_in": "100.5" })).await;
    assert_eq!(
        body["error"],
        json!({ "code": "invalid", "message": "Informe a umidade entre 0 e 100, com até uma casa decimal.", "field": "moisture_in" })
    );
    let (_, body) =
        add(json!({ "read_at": "2026-03-15T07:00:00-03:00", "temperatures": [null, "301", null] }))
            .await;
    assert_eq!(body["error"]["field"], "temperatures.1");
    let (_, body) = add(json!({ "read_at": "2026-03-15T07:00:00-03:00" })).await;
    assert_eq!(
        body["error"]["message"],
        "Informe ao menos um valor da leitura."
    );
    let (status, _) =
        add(json!({ "read_at": "2026-03-15T07:00:00-03:00", "moisture_in": 18, "x": 1 })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, first) =
        add(json!({ "read_at": "2026-03-15T07:00:00-03:00", "moisture_in": 18 })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) =
        add(json!({ "read_at": "2026-03-15T07:00:00-03:00", "moisture_in": 17 })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        body["error"],
        json!({ "code": "reading_exists", "message": "Já há uma leitura neste horário." })
    );

    let reading = first["data"]["readings"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, moved) = api
        .owner(
            Method::PATCH,
            &format!("/drying-shifts/{id}/readings/{reading}"),
            Some(json!({ "read_at": "2026-03-15T07:30:00-03:00", "moisture_out": "13.5" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(
        moved["data"]["readings"][0]["read_at"],
        "2026-03-15T10:30:00Z"
    );
    assert_eq!(moved["data"]["readings"][0]["moisture_out"], "13.5");
    let (status, removed) = api
        .owner(
            Method::DELETE,
            &format!("/drying-shifts/{id}/readings/{reading}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(removed["data"]["readings"], json!([]));
    assert_eq!(actions(&api.pool, "drying.reading.update").await.len(), 1);
    assert_eq!(actions(&api.pool, "drying.reading.remove").await.len(), 1);

    let (status, future) = api
        .open(As::Owner, dryer, json!({ "date": "2999-01-01" }))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(future["error"]["message"], "A data não pode ser no futuro.");
    let (status, bad) = api
        .open(
            As::Owner,
            dryer,
            json!({ "period": "night", "readings": [{ "read_at": "2026-03-15T19:00:00-03:00" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad["error"]["field"], "readings.0.moisture_in");

    let (status, body) = api
        .owner(Method::POST, &format!("/dryers/{dryer}/purge"), None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "dryer_in_use");
}

#[sqlx::test(migrations = false)]
async fn a_key_reads_and_fixes_the_log_but_never_opens_a_shift_or_adds_a_reading(pool: PgPool) {
    let api = api(&pool).await;
    let dryer = api.dryer("Secador 1").await;
    let (_, opened) = api.open(As::Owner, dryer, json!({})).await;
    let id = opened["data"]["id"].as_str().unwrap().to_string();
    let other = api.dryer("Secador 2").await;

    let (status, _) = api
        .open(As::Key(&["drying_shift:create"]), other, json!({}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = api
        .call(
            As::Key(&["drying_shift:create"]),
            Method::POST,
            &format!("/drying-shifts/{id}/readings"),
            Some(json!({ "read_at": "2026-03-15T07:00:00-03:00", "moisture_in": 18 })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = api
        .open(As::Member(&["drying_shift:read"]), other, json!({}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = api
        .call(
            As::Key(&["drying_shift:read"]),
            Method::GET,
            &format!("/drying-shifts/{id}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = api
        .call(
            As::Key(&["drying_shift:update"]),
            Method::PATCH,
            &format!("/drying-shifts/{id}"),
            Some(json!({ "notes": "Ajuste" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = api
        .call(
            As::Member(&["dryer:read"]),
            Method::POST,
            "/dryers",
            Some(json!({ "name": "X" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = api
        .call(
            As::Member(&["drying_shift:delete"]),
            Method::POST,
            &format!("/drying-shifts/{id}/purge"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = api
        .call(
            As::Stranger,
            Method::GET,
            &format!("/drying-shifts/{id}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = api
        .call(
            As::Member(&["drying_shift:delete"]),
            Method::DELETE,
            &format!("/drying-shifts/{id}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}
