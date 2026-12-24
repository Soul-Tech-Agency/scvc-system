use std::collections::BTreeSet;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request};
use serde_json::{Value, json};
use shared_kernel::events::{CompanyPurged, EventEnvelope, UserPurged};
use shared_kernel::{Caller, CallerKind};
use tower::ServiceExt;
use utoipa::PartialSchema;

use super::*;
use crate::application::ports::catalog_options::CategoryOption;
use crate::application::ports::finance_figures::{CategoryAmount, CategoryKind, CategoryMonths};
use crate::application::ports::product_catalog::ProductMeasure;
use crate::application::usecases::fixtures::{
    World, card, formatted, harvest, metric, op, product, today,
};
use crate::enterprise::value_objects::month_window::month_of;
use crate::infra::database::testing::{actions, migrate};
use crate::infra::events::subscribers;

struct Api {
    router: Router,
    world: World,
    pool: PgPool,
}

async fn api(pool: &PgPool) -> Api {
    migrate(pool).await;
    without_tables(pool)
}

fn without_tables(pool: &PgPool) -> Api {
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
async fn a_card_follows_the_permission_when_it_goes_and_comes_back(pool: PgPool) {
    let api = api(&pool).await;
    api.put(0, &[card(cash())]).await;

    for (permission, state, shown) in [
        ("account:read", "ok", json!("1000.00")),
        ("title:read", "no_permission", Value::Null),
        ("account:read", "ok", json!("1000.00")),
    ] {
        let (_, body) = api
            .send(
                api.world.member(&[permission]),
                CompanyKind::GrainMerchant,
                Method::GET,
                "/dashboard/values",
                None,
            )
            .await;

        let value = &body["data"]["cards"][0];
        assert_eq!(value["state"], state);
        assert_eq!(value["value"], shown);
        assert_eq!(value["reason"], Value::Null);
    }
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
    let [user, company, _] = subscribers(pool.clone()).try_into().ok().unwrap();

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

#[sqlx::test(migrations = false)]
async fn a_preview_without_permission_reads_no_source(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let untyped = op("add", &[cash(), world.stock(world.corn, json!({}))]);
    let fuel = world.stock(world.diesel, json!({ "harvest": "current" }));

    for hidden in [card(untyped), card(fuel), formatted("percent", cash())] {
        let (status, body) = api
            .send(
                world.member(&["title:read", "product:read"]),
                CompanyKind::GrainMerchant,
                Method::POST,
                "/dashboard/preview",
                Some(json!({ "card": hidden })),
            )
            .await;

        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["data"]["state"], "no_permission");
        assert_eq!(body["data"]["value"], Value::Null);
    }
    assert!(world.sources.calls().is_empty());
    assert_eq!(world.sources.read(|figures| figures.opened), 0);
}

#[sqlx::test(migrations = false)]
async fn another_companys_ids_answer_as_unknown_ones(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let neighbour = &world.neighbour;
    let cards = |grain: Uuid, fuel: Uuid, harvest: Uuid| {
        [
            card(world.stock(fuel, json!({ "harvest": "current" }))),
            card(world.stock(fuel, json!({ "harvest": harvest }))),
            card(op("add", &[cash(), world.stock(grain, json!({}))])),
            formatted("percent", world.stock(grain, json!({}))),
            card(world.stock(world.soy, json!({ "harvest": harvest }))),
        ]
    };
    let foreign = cards(neighbour.grain, neighbour.fuel, neighbour.harvest);
    let unknown = cards(Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());

    for own in &foreign[..4] {
        let owner = Actor::user(
            None,
            Uuid::now_v7(),
            neighbour.company_id,
            true,
            BTreeSet::new(),
        );
        let (status, _) = api
            .send(
                owner,
                CompanyKind::GrainMerchant,
                Method::POST,
                "/dashboard/preview",
                Some(json!({ "card": own })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{own}");
    }

    for (foreign, unknown) in foreign.iter().zip(&unknown) {
        let mut answers = Vec::new();
        for card in [foreign, unknown] {
            let (status, mut body) = api.preview(json!({ "card": card })).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            assert!(!body.to_string().contains("vizinh"), "{body}");
            body["data"].as_object_mut().unwrap().remove("id");
            answers.push(body);
        }
        assert_eq!(answers[0], answers[1]);
        assert_eq!(answers[0]["data"]["state"], "unavailable");
        assert_eq!(answers[0]["data"]["reason"], json!({ "code": "not_found" }));
    }

    let (status, body) = api.put(0, &foreign).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!body.to_string().contains("vizinh"), "{body}");
}

#[sqlx::test(migrations = false)]
async fn a_source_that_fails_is_named_by_its_code(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let fixed = world.stock(world.soy, json!({ "harvest": world.soy_harvest }));
    api.put(
        0,
        &[
            card(cash()),
            card(world.stock(world.diesel, json!({}))),
            card(fixed),
        ],
    )
    .await;

    for (source, states) in [
        ("products", ["ok", "failed", "failed"]),
        ("harvests", ["ok", "ok", "failed"]),
    ] {
        world
            .sources
            .change(|figures| figures.failing = [source].into());
        let (status, body) = api.owner(Method::GET, "/dashboard/values", None).await;

        assert_eq!(status, StatusCode::OK);
        let values = body["data"]["cards"].as_array().unwrap();
        assert_eq!(values.len(), states.len());
        for (value, state) in values.iter().zip(states) {
            assert_eq!(value["state"], state, "{source}: {value}");
            let reason = if state == "failed" {
                json!({ "code": "source_failed" })
            } else {
                Value::Null
            };
            assert_eq!(value["reason"], reason);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_card_past_the_deadline_says_so() {
    let pool = PgPool::connect_lazy("postgres://localhost/unused").unwrap();
    let api = without_tables(&pool);
    api.world.sources.change(|figures| {
        figures.slow.extend([
            ("account_balance", Duration::from_secs(6)),
            ("titles_totals", Duration::from_secs(7)),
            ("unsigned_contracts", Duration::from_secs(7)),
        ]);
    });
    let formula = op(
        "add",
        &[
            cash(),
            metric("finance.receivable_open", json!({})),
            metric("finance.unsigned_contracts", json!({})),
            metric("inventory.negative_count", json!({})),
        ],
    );

    let (status, body) = api.preview(json!({ "card": card(formula) })).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["state"], "failed");
    assert_eq!(body["data"]["reason"], json!({ "code": "deadline" }));
}

#[sqlx::test(migrations = false)]
async fn a_metric_the_kind_does_not_have_says_so(pool: PgPool) {
    let api = api(&pool).await;
    let price = metric(
        "finance.board_price",
        json!({ "product_id": api.world.soy }),
    );

    let (_, body) = api
        .send(
            api.world.owner(),
            CompanyKind::Farm,
            Method::POST,
            "/dashboard/preview",
            Some(json!({ "card": card(price) })),
        )
        .await;

    assert_eq!(body["data"]["state"], "unavailable");
    assert_eq!(body["data"]["reason"], json!({ "code": "not_served" }));
}

#[sqlx::test(migrations = false)]
async fn a_preview_refuses_a_formula_without_the_type_of_the_harvest(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let formula = op("add", &[cash(), world.stock(world.corn, json!({}))]);

    let (status, body) = api.preview(json!({ "card": card(formula) })).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body, "field"), "card/formula");
    assert_eq!(
        error(&body, "message"),
        "Escolha o tipo de safra para Milho."
    );
}

#[sqlx::test(migrations = false)]
async fn a_preview_with_a_call_for_each_of_12_crops_fits_in_the_limit(pool: PgPool) {
    let api = api(&pool).await;
    let mut leaves = Vec::new();
    api.world.sources.change(|figures| {
        for index in 0..12 {
            let crop = format!("crop-{index}");
            let grain = product(&crop, Some(&crop), ProductMeasure::Kilogram);
            leaves.push(metric(
                "finance.position_uncovered",
                json!({ "product_id": grain.id, "harvest": "current", "season": "none" }),
            ));
            figures.products.push(grain);
            figures.harvests.push(harvest(&crop, &crop, None, 1, 1));
        }
    });
    let formula = op("add", &[op("add", &leaves[..6]), op("add", &leaves[6..])]);

    let (status, body) = api.preview(json!({ "card": card(formula) })).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["state"], "ok");
    assert_eq!(api.world.sources.calls().len(), 26);
}

#[sqlx::test(migrations = false)]
async fn a_merchant_with_4_crops_and_4_harvests_of_each_fits_in_the_limit(pool: PgPool) {
    let api = api(&pool).await;
    let mut cards = Vec::new();
    api.world.sources.change(|figures| {
        for index in 0..4 {
            let crop = format!("crop-{index}");
            let grain = product(&crop, Some(&crop), ProductMeasure::Kilogram);
            let current = json!({ "product_id": grain.id, "harvest": "current" });
            for owner in ["company", "third_parties"] {
                cards.push(card(
                    api.world
                        .stock(grain.id, json!({ "harvest": "current", "owner": owner })),
                ));
            }
            for id in [
                "finance.contracts_to_deliver",
                "finance.position_uncovered",
                "finance.average_purchase_price",
            ] {
                cards.push(card(metric(id, current.clone())));
            }
            figures.products.push(grain);
            for season in [None, Some("first"), Some("second"), Some("third")] {
                figures.harvests.push(harvest(&crop, &crop, season, 1, 1));
            }
        }
    });
    let plain = |id: &str| metric(id, json!({}));
    cards.push(card(op(
        "add",
        &[
            cash(),
            plain("finance.receivable_open"),
            plain("finance.receiving_capacity"),
            metric(
                "finance.board_price",
                json!({ "product_id": api.world.soy }),
            ),
        ],
    )));
    cards.push(card(plain("finance.unsigned_contracts")));
    cards.push(card(plain("inventory.negative_count")));

    let (status, body) = api.put(0, &cards).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let before = api.world.sources.calls().len();
    let (status, body) = api.owner(Method::GET, "/dashboard/values", None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(api.world.sources.calls().len() - before, 47);
    for value in body["data"]["cards"].as_array().unwrap() {
        assert!(value["state"] == "ok" || value["reason"]["code"] == "no_priced_purchase");
    }
}

#[sqlx::test(migrations = false)]
async fn an_average_with_nothing_priced_says_so_without_an_id(pool: PgPool) {
    let api = api(&pool).await;
    for (id, code) in [
        ("finance.average_purchase_price", "no_priced_purchase"),
        ("finance.average_sale_price", "no_priced_sale"),
    ] {
        let average = metric(
            id,
            json!({ "product_id": api.world.corn, "harvest": "current" }),
        );

        let (status, body) = api.preview(json!({ "card": card(average) })).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["data"]["state"], "unavailable");
        assert_eq!(body["data"]["reason"], json!({ "code": code }));
        assert_eq!(body["data"]["value"], Value::Null);
        assert_eq!(body["data"]["lines"], Value::Null);
    }
}

#[sqlx::test(migrations = false)]
async fn cards_are_reordered_by_a_save(pool: PgPool) {
    let api = api(&pool).await;
    let first = card(cash());
    let second = card(metric("finance.payable_open", json!({})));
    api.put(0, &[first.clone(), second.clone()]).await;

    api.put(1, &[second.clone(), first.clone()]).await;

    for uri in ["/dashboard", "/dashboard/values"] {
        let (_, body) = api.owner(Method::GET, uri, None).await;
        let ids: Vec<&Value> = body["data"]["cards"]
            .as_array()
            .unwrap()
            .iter()
            .map(|card| &card["id"])
            .collect();
        assert_eq!(ids, [&second["id"], &first["id"]], "{uri}");
    }
}

fn known() -> Value {
    card(json!({ "metric": "finance.account_balance" }))
}

fn chart() -> Value {
    json!({
        "id": Uuid::now_v7(), "kind": "chart", "title": "Vendas da Maria", "width": 2,
        "months": 6, "format": "auto",
        "series": [
            { "label": "Soja", "formula": { "metric": "finance.sold", "params": { "of": "month" } } },
            { "label": "Milho", "formula": { "const": "1" } },
        ],
    })
}

fn unsupported(card: &Value) -> Value {
    json!({ "id": card["id"], "kind": "unsupported" })
}

fn ids(body: &Value) -> Vec<Value> {
    let cards = body["data"]["cards"].as_array().unwrap();
    cards.iter().map(|card| card["id"].clone()).collect()
}

impl Api {
    async fn store(&self, cards: &[Value]) {
        sqlx::query(
            "INSERT INTO dashboard.dashboards
               (id, company_id, user_id, version, layout_schema, layout, created_at, updated_at)
             VALUES ($1, $2, $3, 1, 1, $4, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(self.world.company_id)
        .bind(self.world.user_id)
        .bind(json!({ "cards": cards }))
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn stored(&self) -> Value {
        sqlx::query_scalar::<_, Value>("SELECT layout->'cards' FROM dashboard.dashboards")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn a_stored_card_out_of_this_version_does_not_stop_the_others(pool: PgPool) {
    let api = api(&pool).await;
    let mut metric_unknown = card(metric("payroll.total", json!({})));
    metric_unknown["title"] = json!("Folha");
    let mut field_unknown = known();
    field_unknown["note"] = json!("x");
    let mut no_formula = known();
    no_formula.as_object_mut().unwrap().remove("formula");
    let (first, last) = (known(), known());
    let cards = [
        first.clone(),
        chart(),
        metric_unknown.clone(),
        field_unknown,
        no_formula,
        last.clone(),
    ];
    api.store(&cards).await;

    let (status, read) = api.owner(Method::GET, "/dashboard", None).await;
    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(ids(&read), cards.each_ref().map(|card| card["id"].clone()));
    assert_eq!(read["data"]["cards"][0], first);
    assert_eq!(
        read["data"]["cards"][1],
        json!({
            "id": cards[1]["id"], "kind": "unsupported", "title": "Vendas da Maria", "width": 2,
        })
    );
    for index in 2..5 {
        assert_eq!(read["data"]["cards"][index]["kind"], "unsupported");
    }

    let (status, values) = api.owner(Method::GET, "/dashboard/values", None).await;
    assert_eq!(status, StatusCode::OK, "{values}");
    assert_eq!(ids(&values), [first["id"].clone(), last["id"].clone()]);
    assert_eq!(values["data"]["cards"][1]["state"], "ok");

    let preview = |card: &Value| api.preview(json!({ "card_id": card["id"] }));
    assert_eq!(preview(&first).await.0, StatusCode::OK);
    assert_eq!(preview(&metric_unknown).await.0, StatusCode::NOT_FOUND);
    assert_eq!(api.stored().await, json!(cards));
}

#[sqlx::test(migrations = false)]
async fn an_unsupported_card_survives_every_save_unchanged(pool: PgPool) {
    let api = api(&pool).await;
    let (first, chart, last) = (known(), chart(), known());
    api.store(&[first.clone(), chart.clone(), last.clone()])
        .await;

    let (status, saved) = api
        .put(1, &[last.clone(), unsupported(&chart), first.clone()])
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["cards"][1]["title"], "Vendas da Maria");
    assert_eq!(
        api.stored().await,
        json!([last.clone(), chart.clone(), first.clone()])
    );

    let mut answered = saved["data"]["cards"][1].clone();
    answered["title"] = json!("Outro");
    let (status, _) = api.put(2, &[answered, first.clone(), last.clone()]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        api.stored().await,
        json!([chart.clone(), first.clone(), last.clone()])
    );

    let (status, saved) = api.put(3, &[last.clone(), first.clone()]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids(&saved)[0], chart["id"]);
    assert_eq!(api.stored().await, json!([chart, last, first]));
}

#[sqlx::test(migrations = false)]
async fn an_unsupported_card_leaves_only_by_name_or_with_the_whole_layout(pool: PgPool) {
    let api = api(&pool).await;
    let (first, chart, other) = (known(), chart(), chart());
    api.store(&[first.clone(), chart.clone(), other.clone()])
        .await;
    let remove = |version: i32, cards: Value, id: &Value| {
        api.owner(
            Method::PUT,
            "/dashboard",
            Some(json!({ "version": version, "cards": cards, "remove_unsupported": [id] })),
        )
    };

    let cards = json!([first.clone(), unsupported(&other)]);
    let (status, saved) = remove(1, cards.clone(), &chart["id"]).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(api.stored().await, json!([first, other]));
    for id in [&chart["id"], &other["id"]] {
        let (status, body) = remove(2, cards.clone(), id).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error(&body, "code"), "bad_request");
    }
    let (status, body) = remove(2, cards, &first["id"]).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error(&body, "code"), "conflict");

    let body = json!({ "version": 2 });
    let (status, _) = api.owner(Method::DELETE, "/dashboard", Some(body)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(api.stored().await, json!([]));
}

#[sqlx::test(migrations = false)]
async fn a_readable_card_may_take_the_id_of_one_removed_in_the_same_save(pool: PgPool) {
    let api = api(&pool).await;
    let stored = chart();
    api.store(std::slice::from_ref(&stored)).await;
    let mut card = known();
    card["id"] = stored["id"].clone();

    let body = json!({ "version": 1, "cards": [card], "remove_unsupported": [stored["id"]] });
    let (status, saved) = api.owner(Method::PUT, "/dashboard", Some(body)).await;

    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["cards"], json!([card]));
    assert_eq!(api.stored().await, json!([card]));
}

#[sqlx::test(migrations = false)]
async fn a_forged_unsupported_card_is_a_bad_request(pool: PgPool) {
    let api = api(&pool).await;
    let forged = unsupported(&chart());
    assert_eq!(
        api.put(0, std::slice::from_ref(&forged)).await.0,
        StatusCode::BAD_REQUEST
    );
    let (number, stored) = (known(), chart());
    api.store(&[number.clone(), stored.clone()]).await;
    let mut in_its_place = known();
    in_its_place["id"] = stored["id"].clone();

    for sent in [forged, in_its_place, stored.clone()] {
        let (status, body) = api.put(1, &[sent]).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error(&body, "code"), "bad_request");
    }
    let (status, body) = api.put(1, &[unsupported(&number)]).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error(&body, "code"), "conflict");
    assert!(error(&body, "message").contains("Recarregue"));
    assert_eq!(api.put(0, &[]).await.0, StatusCode::CONFLICT);
    assert_eq!(api.stored().await, json!([number, stored]));
    assert!(actions(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_save_with_no_room_for_the_card_it_left_out_writes_nothing(pool: PgPool) {
    let api = api(&pool).await;
    let stored = chart();
    api.store(std::slice::from_ref(&stored)).await;
    let mut cards: Vec<Value> = (0..24).map(|_| known()).collect();

    let (status, body) = api.put(1, &cards).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body, "field"), "cards");
    assert_eq!(api.stored().await, json!([stored]));
    assert!(actions(&pool).await.is_empty());

    cards.pop();
    let (status, saved) = api.put(1, &cards).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids(&saved).len(), 24);
}

#[sqlx::test(migrations = false)]
async fn an_error_names_the_position_sent_and_suggestions_wait_for_an_empty_layout(pool: PgPool) {
    let api = api(&pool).await;
    let stored = chart();
    api.store(std::slice::from_ref(&stored)).await;
    let refused = card(
        api.world
            .stock(api.world.diesel, json!({ "harvest": "current" })),
    );

    let (status, body) = api.put(1, &[unsupported(&stored), refused.clone()]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&body, "field"), "cards/1/formula");
    let (_, body) = api.put(1, &[refused]).await;
    assert_eq!(error(&body, "field"), "cards/0/formula");

    let body = json!({ "version": 1 });
    let (status, body) = api
        .owner(Method::POST, "/dashboard/suggestions", Some(body))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error(&body, "code"), "dashboard_not_empty");
}

#[sqlx::test(migrations = false)]
async fn the_audit_keeps_an_unsupported_card_as_stored_and_personal_whole(pool: PgPool) {
    let api = api(&pool).await;
    let (first, chart) = (known(), chart());
    api.store(&[chart.clone(), first.clone()]).await;

    api.put(1, &[first, unsupported(&chart)]).await;

    let written = actions(&pool).await;
    assert_eq!(
        written[0].personal_fields,
        ["/cards/0", "/cards/1/title", "/cards/0/title", "/cards/1"]
    );
    let action = serde_json::to_value(&written[0]).unwrap();
    assert_eq!(action["before"]["cards"][0], chart);
    assert_eq!(action["after"]["cards"][1], chart);
}

fn ready(chart: &str, options: Value) -> Value {
    json!({
        "id": Uuid::now_v7(), "kind": "chart", "title": "Contas da Maria", "width": 2,
        "ready": { "chart": chart, "options": options },
    })
}

impl Api {
    async fn chart(&self, body: Value) -> (StatusCode, Value) {
        self.owner(Method::POST, "/dashboard/charts/preview", Some(body))
            .await
    }
}

#[sqlx::test(migrations = false)]
async fn a_chart_is_saved_among_the_numbers_and_only_its_title_is_personal(pool: PgPool) {
    let api = api(&pool).await;
    let ready = ready(
        "money_in_and_out",
        json!({ "months": 6, "account_id": Uuid::now_v7() }),
    );
    let (series, number) = (chart(), known());
    api.store(std::slice::from_ref(&series)).await;

    let sent = [number.clone(), ready.clone(), unsupported(&series)];
    let (status, saved) = api.put(1, &sent).await;
    let (_, values) = api.owner(Method::GET, "/dashboard/values", None).await;

    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["cards"][1], ready);
    assert_eq!(api.stored().await[1], ready);
    assert_eq!(ids(&values), [number["id"].clone()]);
    let written = actions(&pool).await;
    assert_eq!(
        written[0].personal_fields,
        ["/cards/0", "/cards/0/title", "/cards/1/title", "/cards/2"]
    );
    let action = serde_json::to_value(&written[0]).unwrap();
    assert_eq!(action["after"]["cards"][1], ready);
    assert_eq!(action["after"]["cards"][2]["series"][0]["label"], "Soja");
}

#[sqlx::test(migrations = false)]
async fn a_dashboard_of_charts_only_opens_no_source_for_its_values(pool: PgPool) {
    let api = api(&pool).await;
    api.put(0, &[ready("expected_cash", json!({}))]).await;
    let opened = api.world.sources.read(|figures| figures.opened);

    let (status, values) = api.owner(Method::GET, "/dashboard/values", None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(values["data"]["cards"], json!([]));
    assert_eq!(api.world.sources.read(|figures| figures.opened), opened);
}

#[sqlx::test(migrations = false)]
async fn a_chart_has_the_contracts_shape(pool: PgPool) {
    let api = api(&pool).await;
    let cash = ready("expected_cash", json!({}));
    let category_id = Uuid::now_v7();
    api.world.sources.change(|figures| {
        figures.categories.push((
            CategoryKind::Expense,
            CategoryMonths {
                id: category_id,
                name: "Frete".to_string(),
                is_payroll: false,
                outside: false,
                amounts: vec![CategoryAmount {
                    month: month_of(today()),
                    payroll: false,
                    amount: 12_345,
                }],
            },
        ));
    });

    let (status, unsaved) = api.chart(json!({ "card": cash })).await;
    api.put(0, std::slice::from_ref(&cash)).await;
    let (_, stored) = api.chart(json!({ "card_id": cash["id"] })).await;
    let expenses = ready("expenses_by_category", json!({ "period": "this_month" }));
    let (_, bars) = api.chart(json!({ "card": expenses })).await;

    assert_eq!(status, StatusCode::OK, "{unsaved}");
    assert_eq!(unsaved["meta"]["version"], 0);
    assert_eq!(stored["meta"]["version"], 1);
    assert!(stored["meta"]["evaluated_at"].is_string());
    assert_eq!(stored["data"], unsaved["data"]);
    let mut data = stored["data"].clone();
    let chart = data.as_object_mut().unwrap().remove("chart").unwrap();
    assert_eq!(
        data,
        json!({
            "id": cash["id"], "state": "ok", "value": null, "reason": null, "unit": "brl",
            "warnings": [], "harvests": [], "lines": null,
        })
    );
    assert_eq!(chart["shape"], "columns");
    assert_eq!(chart["notes"], json!(["expected_cash"]));
    assert_eq!(chart["chosen"], json!({ "product": null, "harvest": null }));
    let columns = chart["columns"].as_array().unwrap();
    assert_eq!(
        columns[0],
        json!({ "kind": "month", "month": today().format("%Y-%m").to_string(),
                "in_progress": false })
    );
    assert_eq!(columns[6], json!({ "kind": "later" }));
    assert_eq!(chart["series"][0]["key"], "expected");
    assert_eq!(chart["series"][0]["label"], Value::Null);
    assert_eq!(
        chart["series"][0]["points"][0],
        json!({ "value": "1000.00" })
    );

    let mut bars = bars["data"]["chart"].clone();
    let period = bars.as_object_mut().unwrap().remove("period").unwrap();
    assert_eq!(period["from"], json!(month_of(today())));
    assert_eq!(
        bars,
        json!({
            "shape": "bars", "empty": false,
            "notes": ["grain_and_withheld_left_out", "offsets_included"],
            "chosen": { "product": null, "harvest": null },
            "bars": [{ "key": category_id, "name": { "text": "Frete" }, "value": "123.45" }],
            "rest": null, "total": { "kind": "all", "value": "123.45" },
            "left_out": 0, "without_price": [],
        })
    );
}

#[sqlx::test(migrations = false)]
async fn a_chart_without_the_permission_opens_no_source_and_tells_nothing(pool: PgPool) {
    let api = api(&pool).await;
    let member = api.world.member(&["account:read"]);
    let body = json!({ "card": ready("open_by_due_month", json!({})) });

    let (status, answer) = api
        .send(
            member,
            CompanyKind::Farm,
            Method::POST,
            "/dashboard/charts/preview",
            Some(body),
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(answer["data"]["state"], "no_permission");
    assert_eq!(answer["data"]["chart"], Value::Null);
    assert_eq!(answer["data"]["unit"], Value::Null);
    assert_eq!(api.world.sources.read(|figures| figures.opened), 0);
}

#[sqlx::test(migrations = false)]
async fn each_preview_refuses_the_other_kind_of_card(pool: PgPool) {
    let api = api(&pool).await;
    let (number, ready, series) = (known(), ready("expected_cash", json!({})), chart());
    api.store(&[number.clone(), ready.clone(), series.clone()])
        .await;

    for (answer, field) in [
        (api.chart(json!({ "card": number })).await, "card/kind"),
        (
            api.chart(json!({ "card_id": number["id"] })).await,
            "card_id",
        ),
        (api.preview(json!({ "card": ready })).await, "card/kind"),
        (
            api.preview(json!({ "card_id": ready["id"] })).await,
            "card_id",
        ),
        (api.chart(json!({})).await, "card"),
        (
            api.chart(json!({ "card": ready, "card_id": ready["id"] }))
                .await,
            "card",
        ),
    ] {
        assert_eq!(answer.0, StatusCode::UNPROCESSABLE_ENTITY, "{}", answer.1);
        assert_eq!(error(&answer.1, "field"), field);
    }
    for id in [json!(Uuid::now_v7()), series["id"].clone()] {
        let (status, _) = api.chart(json!({ "card_id": id })).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, _) = api.chart(json!({ "card": series })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn a_saved_card_never_turns_into_the_other_kind(pool: PgPool) {
    let api = api(&pool).await;
    let number = known();
    let mut turned = ready("expected_cash", json!({}));
    turned["id"] = number["id"].clone();
    api.put(0, std::slice::from_ref(&number)).await;

    let (status, answer) = api.put(1, &[turned]).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error(&answer, "field"), "cards/0/kind");
    assert_eq!(api.stored().await[0], number);
}

#[sqlx::test(migrations = false)]
async fn the_catalog_offers_the_charts_and_categories_the_member_may_read(pool: PgPool) {
    let api = api(&pool).await;
    api.world.sources.change(|figures| {
        figures.category_options = [("Frete", false), ("Salários", true)]
            .map(|(name, is_payroll)| CategoryOption {
                id: Uuid::now_v7(),
                name: name.to_string(),
                kind: CategoryKind::Expense,
                is_payroll,
            })
            .into();
    });
    let read = |actor: Actor| {
        api.send(
            actor,
            CompanyKind::Farm,
            Method::GET,
            "/dashboard/catalog",
            None,
        )
    };
    let names = |body: &Value, list: &str, field: &str| -> Vec<String> {
        body["data"][list]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item[field].as_str().unwrap().to_string())
            .collect()
    };

    let (_, all) = read(api.world.owner()).await;
    assert_eq!(names(&all, "charts", "id").len(), 11);
    assert_eq!(
        all["data"]["charts"][10],
        json!({
            "id": "category_by_month", "shape": "columns", "customizable": false,
            "options": [
                { "name": "category_id", "required": true },
                { "name": "months", "required": true },
            ],
        })
    );
    assert_eq!(names(&all, "categories", "name"), ["Frete", "Salários"]);
    assert_eq!(all["data"]["categories"][0]["kind"], "expense");

    let (_, some) = read(api.world.member(&["category:read", "account:read"])).await;
    assert_eq!(names(&some, "charts", "id"), ["balance_by_account"]);
    assert_eq!(names(&some, "categories", "name"), ["Frete"]);
    let (_, none) = read(api.world.member(&["payroll:read"])).await;
    assert_eq!(none["data"]["charts"], json!([]));
    assert_eq!(none["data"]["categories"], json!([]));
}

#[test]
fn the_document_has_the_eight_operations() {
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
            "dashboard_chart_preview",
            "dashboard_get",
            "dashboard_preview",
            "dashboard_put",
            "dashboard_reset",
            "dashboard_suggest",
            "dashboard_values",
        ]
    );
    let schemas = document["components"]["schemas"].as_object().unwrap();
    let mut errors = vec![(ErrorBody::name().into_owned(), ErrorBody::schema())];
    ErrorBody::schemas(&mut errors);
    for name in schemas.keys() {
        assert!(
            name.starts_with("Dashboard") || errors.iter().any(|(error, _)| error == name),
            "{name}"
        );
    }
}
