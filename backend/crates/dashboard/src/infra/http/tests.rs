use std::collections::BTreeSet;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request};
use serde_json::{Value, json};
use shared_kernel::events::{CompanyPurged, EventEnvelope, UserPurged};
use shared_kernel::{Caller, CallerKind};
use tower::ServiceExt;

use super::*;
use crate::application::usecases::fixtures::{World, card, formatted, metric, op};
use crate::infra::database::testing::{actions, migrate};
use crate::infra::events::subscribers;

struct Api {
    router: Router,
    world: World,
    pool: PgPool,
}

async fn api(pool: &PgPool) -> Api {
    migrate(pool).await;
    let world = World::new();
    let sources = Arc::new(world.sources.clone());
    Api {
        router: router(pool.clone(), sources.clone(), sources),
        world,
        pool: pool.clone(),
    }
}

fn cash() -> Value {
    metric("finance.account_balance", json!({}))
}

fn error<'a>(body: &'a Value, name: &str) -> &'a str {
    body["error"][name].as_str().unwrap_or_default()
}

impl Api {
    async fn send(
        &self,
        actor: Actor,
        kind: CompanyKind,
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
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor);
        request.extensions_mut().insert(kind);
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn owner(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let kind = CompanyKind::GrainMerchant;
        self.send(self.world.owner(), kind, method, uri, body).await
    }

    async fn put(&self, version: i32, cards: &[Value]) -> (StatusCode, Value) {
        let body = json!({ "version": version, "cards": cards });
        self.owner(Method::PUT, "/dashboard", Some(body)).await
    }

    async fn preview(&self, body: Value) -> (StatusCode, Value) {
        self.owner(Method::POST, "/dashboard/preview", Some(body))
            .await
    }

    async fn rows(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM dashboard.dashboards")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn a_layout_goes_through_its_versions(pool: PgPool) {
    let api = api(&pool).await;
    let cards = [
        card(cash()),
        card(op("add", &[cash(), json!({ "const": "0.10" })])),
    ];

    let (_, empty) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(empty, json!({ "data": { "version": 0, "cards": [] } }));

    let (status, saved) = api.put(0, &cards).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["version"], 1);
    let (_, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(read, saved);
    assert_eq!(read["data"]["cards"][1]["formula"]["op"], "add");

    let (status, refused) = api.put(0, &[]).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error(&refused, "code"), "conflict");

    let reset = |version: i32| {
        api.owner(
            Method::DELETE,
            "/dashboard",
            Some(json!({ "version": version })),
        )
    };
    assert_eq!(reset(0).await.0, StatusCode::CONFLICT);
    let (status, emptied) = reset(1).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(emptied, json!({ "data": { "version": 2, "cards": [] } }));
    assert_eq!(api.owner(Method::GET, "/dashboard", None).await.1, emptied);
    assert_eq!(api.put(1, &cards).await.0, StatusCode::CONFLICT);
    assert_eq!(api.put(2, &cards).await.1["data"]["version"], 3);
    assert_eq!(api.rows().await, 1);

    let names: Vec<String> = actions(&pool)
        .await
        .into_iter()
        .map(|action| action.action)
        .collect();
    assert_eq!(
        names,
        [
            "dashboard.dashboard.update",
            "dashboard.dashboard.reset",
            "dashboard.dashboard.update"
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_reset_without_a_dashboard_stores_nothing(pool: PgPool) {
    let api = api(&pool).await;

    let (status, body) = api
        .owner(Method::DELETE, "/dashboard", Some(json!({ "version": 0 })))
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["version"], 0);
    assert_eq!(api.rows().await, 0);
    assert!(actions(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn of_two_saves_of_the_same_version_at_once_one_is_a_conflict(pool: PgPool) {
    let api = api(&pool).await;
    let cards = [card(cash())];

    for version in [0, 1] {
        let (one, other) = tokio::join!(api.put(version, &cards), api.put(version, &cards));

        let mut statuses = [one.0, other.0];
        statuses.sort();
        assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
    }
    assert_eq!(actions(&pool).await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_save_that_cannot_read_the_products_stores_nothing(pool: PgPool) {
    let api = api(&pool).await;
    api.world.sources.change(|figures| {
        figures.failing.insert("products");
    });

    let (status, _) = api
        .put(0, &[card(api.world.stock(api.world.soy, json!({})))])
        .await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(api.rows().await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_audit_marks_every_title_as_personal(pool: PgPool) {
    let api = api(&pool).await;
    api.put(0, &[card(cash()), card(cash())]).await;
    api.put(1, &[card(cash())]).await;

    let written = actions(&pool).await;
    let update = &written[1];

    assert_eq!(update.personal_fields, ["/cards/0/title", "/cards/1/title"]);
    assert!(update.subject_ids.contains(&api.world.user_id));
    let update = serde_json::to_value(update).unwrap();
    assert_eq!(update["before"]["cards"].as_array().unwrap().len(), 2);
    assert_eq!(update["after"]["cards"][0]["title"], "Card de teste");
}

#[sqlx::test(migrations = false)]
async fn a_dashboard_is_only_its_members_in_its_company(pool: PgPool) {
    let api = api(&pool).await;
    api.put(0, &[card(cash())]).await;
    let (_, mine) = api.owner(Method::GET, "/dashboard", None).await;
    let card_id = mine["data"]["cards"][0]["id"].clone();
    let world = &api.world;
    let none = BTreeSet::new;
    let others = [
        Actor::user(None, Uuid::now_v7(), world.company_id, true, none()),
        Actor::user(None, world.user_id, Uuid::now_v7(), true, none()),
    ];

    for other in others {
        let send = |method, uri, body| {
            api.send(other.clone(), CompanyKind::GrainMerchant, method, uri, body)
        };
        let (_, read) = send(Method::GET, "/dashboard", None).await;
        assert_eq!(read["data"]["version"], 0);
        let (_, values) = send(Method::GET, "/dashboard/values", None).await;
        assert_eq!(values["data"]["cards"], json!([]));
        let (status, _) = send(
            Method::POST,
            "/dashboard/preview",
            Some(json!({ "card_id": card_id })),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    assert_eq!(api.owner(Method::GET, "/dashboard", None).await.1, mine);
}

#[sqlx::test(migrations = false)]
async fn only_a_person_reaches_the_routes(pool: PgPool) {
    let api = api(&pool).await;
    let version = json!({ "version": 0 });
    let routes = [
        (Method::GET, "/dashboard", None),
        (
            Method::PUT,
            "/dashboard",
            Some(json!({ "version": 0, "cards": [] })),
        ),
        (Method::DELETE, "/dashboard", Some(version.clone())),
        (Method::POST, "/dashboard/suggestions", Some(version)),
        (Method::GET, "/dashboard/catalog", None),
        (Method::GET, "/dashboard/values", None),
        (
            Method::POST,
            "/dashboard/preview",
            Some(json!({ "card": card(cash()) })),
        ),
    ];

    for (method, uri, body) in routes {
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            api.world.company_id,
            ["account:read".to_string()].into(),
        );
        let kind = CompanyKind::GrainMerchant;
        let (status, _) = api.send(key, kind, method.clone(), uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_bad_layout_names_the_card_and_the_field(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let good = card(cash());
    let mut wide = good.clone();
    wide["width"] = json!(4);
    let mut untitled = good.clone();
    untitled["title"] = json!("  ");
    let untyped = card(op("add", &[cash(), world.stock(world.corn, json!({}))]));
    let fuel_harvest = card(world.stock(world.diesel, json!({ "harvest": "current" })));
    let percent = formatted("percent", cash());

    for (bad, field, message) in [
        (wide, "cards/1/width", "largura"),
        (untitled, "cards/1/title", ""),
        (
            card(metric("payroll.total", json!({}))),
            "cards/1/formula",
            "catálogo",
        ),
        (
            untyped,
            "cards/1/formula",
            "Escolha o tipo de safra para Milho.",
        ),
        (
            fuel_harvest,
            "cards/1/formula",
            "Este produto não tem safra.",
        ),
        (percent, "cards/1/format", "porcentagem"),
        (good.clone(), "cards/1/id", "mesmo identificador"),
    ] {
        let (status, body) = api.put(0, &[good.clone(), bad]).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(error(&body, "code"), "invalid");
        assert_eq!(error(&body, "field"), field);
        assert!(error(&body, "message").contains(message), "{body}");
    }
    let many: Vec<Value> = (0..25).map(|_| card(cash())).collect();
    assert_eq!(error(&api.put(0, &many).await.1, "field"), "cards");
    assert_eq!(api.rows().await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_product_is_named_only_to_who_reads_products(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let formula = op("add", &[cash(), world.stock(world.corn, json!({}))]);
    let body = json!({ "version": 0, "cards": [card(formula)] });

    let (_, refused) = api
        .send(
            world.member(&["stock_balance:read"]),
            CompanyKind::GrainMerchant,
            Method::PUT,
            "/dashboard",
            Some(body),
        )
        .await;

    assert_eq!(
        error(&refused, "message"),
        "Escolha o tipo de safra para este produto."
    );
}

#[sqlx::test(migrations = false)]
async fn an_unknown_id_is_saved_and_answers_unavailable(pool: PgPool) {
    let api = api(&pool).await;
    let unknown = Uuid::now_v7();
    let cards = [
        card(op(
            "add",
            &[
                cash(),
                api.world.stock(unknown, json!({ "harvest": "current" })),
            ],
        )),
        formatted("percent", api.world.stock(unknown, json!({}))),
    ];

    let (status, body) = api.put(0, &cards).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, values) = api.owner(Method::GET, "/dashboard/values", None).await;

    for value in values["data"]["cards"].as_array().unwrap() {
        assert_eq!(value["state"], "unavailable");
        assert_eq!(value["reason"], json!({ "code": "not_found" }));
        assert_eq!(value["value"], Value::Null);
    }
}

#[sqlx::test(migrations = false)]
async fn a_layout_that_needs_more_than_48_calls_is_refused(pool: PgPool) {
    let api = api(&pool).await;
    let accounts = |count: usize| -> Vec<Value> {
        (0..count)
            .map(|_| {
                metric(
                    "finance.account_balance",
                    json!({ "account_id": Uuid::now_v7() }),
                )
            })
            .collect()
    };
    let cards = |leaves: Vec<Value>| -> Vec<Value> {
        leaves.chunks(8).map(|args| card(op("add", args))).collect()
    };

    let (status, _) = api.put(0, &cards(accounts(48))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = api.put(1, &cards(accounts(50))).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body, "field"), "cards");
}

#[sqlx::test(migrations = false)]
async fn unknown_fields_and_large_bodies_are_bad_requests(pool: PgPool) {
    let api = api(&pool).await;
    let mut extra = card(cash());
    extra["color"] = json!("red");
    let mut large = card(cash());
    large["title"] = json!("x".repeat(33 * 1024));

    for cards in [json!([extra]), json!([large])] {
        let body = json!({ "version": 0, "cards": cards });
        let (status, _) = api.owner(Method::PUT, "/dashboard", Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let body = json!({ "version": 0, "cards": [], "user_id": Uuid::now_v7() });
    let (status, _) = api.owner(Method::PUT, "/dashboard", Some(body)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn the_values_have_the_contracts_shape(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    api.put(
        0,
        &[
            card(cash()),
            card(world.stock(world.corn, json!({}))),
            card(op(
                "add",
                &[cash(), metric("inventory.negative_count", json!({}))],
            )),
            card(metric(
                "finance.board_price",
                json!({ "product_id": world.corn }),
            )),
        ],
    )
    .await;

    let (status, body) = api.owner(Method::GET, "/dashboard/values", None).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["version"], 1);
    assert!(body["data"]["evaluated_at"].is_string());
    let cards = &body["data"]["cards"];
    let mut first = cards[0].clone();
    first.as_object_mut().unwrap().remove("id");
    assert_eq!(
        first,
        json!({
            "state": "ok", "value": "1000.00", "reason": null, "unit": "brl",
            "warnings": [], "harvests": [], "lines": null,
        })
    );
    assert_eq!(cards[1]["state"], "ok");
    assert_eq!(cards[1]["value"], Value::Null);
    assert_eq!(cards[1]["unit"], "sc");
    assert_eq!(cards[1]["lines"][0]["value"], "20.00");
    assert_eq!(cards[1]["lines"][1]["harvest"]["name"], "Milho sem tipo");
    assert_eq!(cards[1]["harvests"].as_array().unwrap().len(), 2);
    assert_eq!(
        cards[2]["warnings"],
        json!([{ "code": "mixed_units", "units": ["brl", "count"] }])
    );
    assert_eq!(
        cards[3]["reason"],
        json!({ "code": "no_board_price", "product_id": world.corn })
    );
}

#[sqlx::test(migrations = false)]
async fn a_member_who_loses_a_permission_keeps_the_card_without_the_value(pool: PgPool) {
    let api = api(&pool).await;
    api.put(0, &[card(cash())]).await;

    let (_, body) = api
        .send(
            api.world.member(&["title:read"]),
            CompanyKind::GrainMerchant,
            Method::GET,
            "/dashboard/values",
            None,
        )
        .await;

    let value = &body["data"]["cards"][0];
    assert_eq!(value["state"], "no_permission");
    assert_eq!(value["value"], Value::Null);
    assert_eq!(value["reason"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn a_preview_takes_exactly_one_card_and_stores_nothing(pool: PgPool) {
    let api = api(&pool).await;
    let unsaved = card(cash());

    let (status, body) = api.preview(json!({ "card": unsaved })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["value"], "1000.00");
    assert_eq!(body["data"]["id"], unsaved["id"]);
    assert_eq!(api.rows().await, 0);

    for body in [
        json!({}),
        json!({ "card": unsaved, "card_id": unsaved["id"] }),
    ] {
        let (status, _) = api.preview(body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let bad = formatted("percent", cash());
    let (status, body) = api.preview(json!({ "card": bad })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body, "field"), "card/format");

    let stored = json!({ "card_id": unsaved["id"] });
    let (status, _) = api.preview(stored.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    api.put(0, &[unsaved]).await;
    assert_eq!(api.preview(stored).await.1["data"]["value"], "1000.00");
}

#[sqlx::test(migrations = false)]
async fn suggestions_fill_an_empty_dashboard(pool: PgPool) {
    let api = api(&pool).await;
    let suggest = |version: i32| {
        api.owner(
            Method::POST,
            "/dashboard/suggestions",
            Some(json!({ "version": version })),
        )
    };

    let (status, body) = suggest(0).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["meta"], json!({ "truncated": false }));
    let cards = body["data"]["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 11);
    let (status, refused) = suggest(1).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error(&refused, "code"), "dashboard_not_empty");

    let (_, values) = api.owner(Method::GET, "/dashboard/values", None).await;
    for value in values["data"]["cards"].as_array().unwrap() {
        assert_eq!(value["state"], "ok", "{value}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_catalog_follows_the_permissions_and_the_kind(pool: PgPool) {
    let api = api(&pool).await;
    let catalog = |actor: Actor, kind: CompanyKind| {
        api.send(actor, kind, Method::GET, "/dashboard/catalog", None)
    };
    let ids = |body: &Value| -> Vec<String> {
        body["data"]["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|metric| metric["id"].as_str().unwrap().to_string())
            .collect()
    };

    let (_, all) = catalog(api.world.owner(), CompanyKind::GrainMerchant).await;
    assert_eq!(ids(&all).len(), 17);
    assert_eq!(all["data"]["accounts"].as_array().unwrap().len(), 1);
    let products = all["data"]["products"].as_array().unwrap();
    assert_eq!(products[2]["crop"], Value::Null);
    assert_eq!(products[2]["grain"], false);
    let harvests = all["data"]["harvests"].as_array().unwrap();
    assert_eq!(harvests[0]["season"], Value::Null);
    assert_eq!(harvests[0]["current"], true);
    assert_eq!(harvests[3]["current"], false);

    let (_, farm) = catalog(api.world.owner(), CompanyKind::Farm).await;
    assert!(ids(&farm).contains(&"finance.contracts_to_deliver".to_string()));
    for hidden in [
        "finance.contracts_to_receive",
        "finance.position_bought",
        "finance.average_purchase_price",
        "finance.receiving_capacity",
        "finance.board_price",
    ] {
        assert!(!ids(&farm).contains(&hidden.to_string()), "{hidden}");
    }

    let member = api.world.member(&["account:read"]);
    let (_, some) = catalog(member, CompanyKind::GrainMerchant).await;
    assert_eq!(ids(&some), ["finance.account_balance"]);
    assert_eq!(some["data"]["products"], json!([]));
    assert_eq!(some["data"]["harvests"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn a_purge_deletes_its_dashboards_once(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let other_company = Uuid::now_v7();
    let other_user = Uuid::now_v7();
    let save = |user_id: Uuid, company_id: Uuid| {
        api.send(
            Actor::user(None, user_id, company_id, true, BTreeSet::new()),
            CompanyKind::GrainMerchant,
            Method::PUT,
            "/dashboard",
            Some(json!({ "version": 0, "cards": [card(cash())] })),
        )
    };
    save(world.user_id, world.company_id).await;
    save(world.user_id, other_company).await;
    save(other_user, world.company_id).await;
    save(other_user, other_company).await;
    let caller = Caller::new(None, CallerKind::System);
    let user_purged = EventEnvelope::new(
        &caller,
        &UserPurged {
            user_id: world.user_id,
        },
    );
    let company_purged = EventEnvelope::new(
        &caller,
        &CompanyPurged {
            company_id: other_company,
        },
    );
    let [user, company] = subscribers(pool.clone()).try_into().ok().unwrap();

    user.handle(&user_purged).await.unwrap();
    assert_eq!(api.rows().await, 2);
    company.handle(&company_purged).await.unwrap();
    assert_eq!(api.rows().await, 1);

    save(world.user_id, world.company_id).await;
    user.handle(&user_purged).await.unwrap();
    company.handle(&company_purged).await.unwrap();
    assert_eq!(api.rows().await, 2);
    let purges: Vec<String> = actions(&pool)
        .await
        .into_iter()
        .map(|action| action.action)
        .filter(|action| action.ends_with("purged"))
        .collect();
    assert_eq!(
        purges,
        ["dashboard.user_purged", "dashboard.company_purged"]
    );
}

#[test]
fn the_document_has_the_seven_operations() {
    let document = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let mut ids: Vec<&str> = document["paths"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|path| path.as_object().unwrap().values())
        .filter_map(|operation| operation["operationId"].as_str())
        .collect();
    ids.sort_unstable();

    assert_eq!(
        ids,
        [
            "dashboard_catalog",
            "dashboard_get",
            "dashboard_preview",
            "dashboard_put",
            "dashboard_reset",
            "dashboard_suggest",
            "dashboard_values",
        ]
    );
    let schemas = document["components"]["schemas"].as_object().unwrap();
    for name in schemas.keys() {
        assert!(
            name.starts_with("Dashboard") || name.starts_with("Error") || name == "PeriodScope",
            "{name}"
        );
    }
}
